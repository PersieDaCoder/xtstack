use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine;
use clap::Subcommand;
use serde_json::json;
use xtstack_core::dates::{Day, local_iso};
use xtstack_core::html::to_text;
use xtstack_core::live::{
    Data, Read, load_any_with, load_item_detail_with, parse_link, run_query_with, search_items_with,
};
use xtstack_core::model::{Hours, ItemRef, Person, Project, WorkItem};
use xtstack_core::write::{
    FieldEdit, FieldValue, ItemPatch, ItemRel, LinkEdit, NewItem, Spot, Upload, Write, field,
};

use crate::context::Context;
use crate::output::text_columns;
use crate::util::{html_from_text, write_error, write_ok};

#[derive(Subcommand, Debug)]
pub enum ItemCmd {
    /// Show one work item and its details (ID or Azure DevOps URL)
    Show { id: String },
    /// List work items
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
        /// All assigned items (default lists items assigned to me)
        #[arg(long)]
        all: bool,
        /// Exclude closed and removed items (default for my work)
        #[arg(long)]
        open: bool,
        /// Only items in this state
        #[arg(long)]
        state: Option<String>,
        /// Only items of this work item type
        #[arg(long = "type")]
        kind: Option<String>,
        /// Only items assigned to this person
        #[arg(long)]
        assignee: Option<String>,
        /// Only items in this iteration (short name or full path)
        #[arg(long)]
        iteration: Option<String>,
        /// Only items with these tags
        #[arg(long)]
        tags: Option<String>,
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
        /// Description text or HTML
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
        /// Comment text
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
        /// New comment text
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
            list(query, search, all, open, state, kind, assignee, iteration, tags, top, ctx)
        }
        ItemCmd::Search { words, top } => search(words, top, ctx),
        ItemCmd::Create { kind, title, description, description_file, parent, assignee, acceptance, estimate, field: fields, hyperlink } => {
            create(kind, title, description, description_file, parent, assignee, acceptance, estimate, fields, hyperlink, ctx)
        }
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
    let link = parse_link(typed).ok_or_else(|| format!("{typed} is not a work item ID or Azure DevOps URL"))?;
    let found = ctx.found()?;
    let matches = load_any_with(ctx.transport(), found, &link);
    let mut items: Vec<WorkItem> = matches.items;
    if let Some(org) = &ctx.options.org {
        let org = crate::context::normalise_org(org).unwrap_or_else(|_| org.clone());
        items.retain(|i| i.org.eq_ignore_ascii_case(&org));
    }
    if let Some(account) = &ctx.options.account {
        items.retain(|i| i.account.eq_ignore_ascii_case(account));
    }
    if items.is_empty() {
        let detail = if matches.notes.is_empty() { "it was not found, or it is hidden from your accounts".into() } else { matches.notes.join("; ") };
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
    let detail = load_item_detail_with(ctx.transport(), found.clone(), &item.reference())?;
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
    ctx.format.line(&format!("{} {} [{}] {}", w.kind, w.id, w.state, w.title));
    ctx.format.line(&format!("  org/project: {}/{}", w.org, w.project));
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

fn query_for(
    all: bool,
    open: bool,
    state: &Option<String>,
    kind: &Option<String>,
    assignee: &Option<String>,
    iteration: &Option<String>,
    tags: &Option<String>,
) -> String {
    let quote = |text: &str| format!("'{}'", text.replace('\'', "''"));
    let mut clauses = vec!["[System.TeamProject] = @project".to_string()];
    if !all {
        match assignee.as_deref() {
            Some(name) if !name.is_empty() && !name.eq_ignore_ascii_case("@me") => clauses.push(format!("[System.AssignedTo] = {}", quote(name))),
            _ => clauses.push("[System.AssignedTo] = @Me".into()),
        }
    } else if let Some(name) = assignee.as_deref().filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("@me")) {
        clauses.push(format!("[System.AssignedTo] = {}", quote(name)));
    }
    if let Some(state) = state.as_deref().filter(|s| !s.is_empty()) {
        clauses.push(format!("[System.State] = {}", quote(state)));
    } else if open || !all {
        clauses.push("[System.State] NOT IN ('Closed', 'Removed', 'Done', 'Completed', 'Cancelled')".into());
    }
    if let Some(kind) = kind.as_deref().filter(|k| !k.is_empty()) {
        clauses.push(format!("[System.WorkItemType] = {}", quote(kind)));
    }
    if let Some(iteration) = iteration.as_deref().filter(|i| !i.is_empty()) {
        clauses.push(format!("[System.IterationPath] = {}", quote(iteration)));
    }
    if let Some(tags) = tags.as_deref().filter(|t| !t.is_empty()) {
        clauses.push(format!("[System.Tags] CONTAINS {}", quote(tags)));
    }
    format!("SELECT [System.Id] FROM WorkItems WHERE {} ORDER BY [System.ChangedDate] DESC", clauses.join(" AND "))
}

fn print_items(set: &xtstack_core::model::ItemSet, ctx: &Context) {
    if ctx.format.json {
        let _ = ctx.format.data(set);
        return;
    }
    let rows: Vec<Vec<String>> = set
        .items
        .iter()
        .map(|i| vec![i.org.clone(), i.project.clone(), i.id.to_string(), i.kind.clone(), i.state.clone(), i.assigned_to.clone(), i.title.clone()])
        .collect();
    if rows.is_empty() {
        ctx.format.line("No work items found.");
    } else {
        ctx.format.line_always(&text_columns(&rows, &["ORG", "PROJECT", "ID", "TYPE", "STATE", "ASSIGNEE", "TITLE"]));
    }
    for note in &set.notes {
        ctx.format.line(note);
    }
}

fn validate_filters(ctx: &Context, place: &Project, state: &Option<String>, kind: &Option<String>) -> Result<(), String> {
    let state = state.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let kind = kind.as_deref().map(str::trim).filter(|k| !k.is_empty());
    if state.is_none() && kind.is_none() {
        return Ok(());
    }
    let kinds = match ctx.read(&Read::Kinds(place.clone())) {
        Ok(Data::Kinds(kinds)) => kinds,
        _ => return Ok(()),
    };
    if kinds.is_empty() {
        return Ok(());
    }
    if let Some(kind) = kind
        && !kinds.iter().any(|k| k.name.eq_ignore_ascii_case(kind))
    {
        let mut names: Vec<String> = kinds.iter().map(|k| k.name.clone()).collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        return Err(format!("work item type {kind:?} is not valid for {}/{}; valid types: {}", place.org, place.project, names.join(", ")));
    }
    if let Some(state) = state {
        let mut valid: Vec<String> = Vec::new();
        for name in kinds.iter().flat_map(|k| k.states.iter().map(|(s, _)| s.clone())) {
            if !valid.iter().any(|v| v.eq_ignore_ascii_case(&name)) {
                valid.push(name);
            }
        }
        if !valid.iter().any(|v| v.eq_ignore_ascii_case(state)) {
            valid.sort_by_key(|n| n.to_lowercase());
            return Err(format!("state {state:?} is not valid for {}/{}; valid states: {}", place.org, place.project, valid.join(", ")));
        }
    }
    Ok(())
}

fn list(
    query: Option<String>,
    search_words: Option<String>,
    all: bool,
    open: bool,
    state: Option<String>,
    kind: Option<String>,
    assignee: Option<String>,
    iteration: Option<String>,
    tags: Option<String>,
    top: Option<usize>,
    ctx: &Context,
) -> Result<(), String> {
    let place = ctx.place(false)?;
    let found = ctx.found()?;
    let mut set = if let Some(words) = search_words {
        search_items_with(ctx.transport(), found, &place, &words)?
    } else {
        if query.is_none() {
            validate_filters(ctx, &place, &state, &kind)?;
        }
        let iteration = iteration.map(|value| {
            let value = value.trim().to_string();
            if !value.is_empty() && !value.contains('\\') { format!("{}\\{}", place.project, value) } else { value }
        });
        let wiql = query.unwrap_or_else(|| query_for(all, open, &state, &kind, &assignee, &iteration, &tags));
        run_query_with(ctx.transport(), found, &place, ctx.options.team.as_deref(), &wiql)?
    };
    if let Some(top) = top {
        set.items.truncate(top);
        let ids: Vec<u32> = set.items.iter().map(|i| i.id).collect();
        set.rows.retain(|(id, _)| ids.contains(id));
    }
    print_items(&set, ctx);
    Ok(())
}

fn search(words: String, top: Option<usize>, ctx: &Context) -> Result<(), String> {
    let place = ctx.place(false)?;
    let found = ctx.found()?;
    let mut set = search_items_with(ctx.transport(), found, &place, &words)?;
    if let Some(top) = top {
        set.items.truncate(top);
        let ids: Vec<u32> = set.items.iter().map(|i| i.id).collect();
        set.rows.retain(|(id, _)| ids.contains(id));
    }
    print_items(&set, ctx);
    Ok(())
}

fn canonical_field(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    let known = match lower.as_str() {
        "title" => field::TITLE,
        "state" => field::STATE,
        "assignee" | "assignedto" | "assigned_to" => field::ASSIGNEE,
        "area" | "areapath" | "area_path" => field::AREA,
        "iteration" | "iterationpath" | "iteration_path" => field::ITERATION,
        "tags" => field::TAGS,
        "description" => field::DESCRIPTION,
        "acceptance" | "acceptancecriteria" | "acceptance_criteria" => field::CRITERIA,
        "repro" | "reprosteps" | "repro_steps" => field::REPRO,
        "priority" => field::PRIORITY,
        "severity" => field::SEVERITY,
        "activity" => field::ACTIVITY,
        "estimate" | "originalestimate" => field::ESTIMATE,
        "remaining" | "remainingwork" => field::REMAINING,
        "completed" | "completedwork" => field::COMPLETED,
        "start" | "startdate" => field::START,
        "finish" | "finishdate" => field::FINISH,
        _ => return name.to_string(),
    };
    known.to_string()
}

pub fn resolve_person(ctx: &Context, place: &Project, wanted: &str) -> Result<Option<Person>, String> {
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return Ok(None);
    }
    let data = ctx.read(&Read::People { place: place.clone(), wanted: wanted.to_string() });
    if let Ok(Data::People(people)) = data {
        if let Some(person) = people.iter().find(|p| p.unique.eq_ignore_ascii_case(wanted) || p.name.eq_ignore_ascii_case(wanted)) {
            return Ok(Some(person.clone()));
        }
    }
    if wanted.contains('@') {
        return Ok(Some(Person { id: String::new(), name: wanted.to_string(), unique: wanted.to_string() }));
    }
    Err(format!("no person matches {wanted}; pass an email address from `xtstack meta people`"))
}

pub fn parse_field_edit(ctx: &Context, place: &Project, raw: &str) -> Result<FieldEdit, String> {
    let (name, value) = raw.split_once('=').ok_or_else(|| format!("field value must be FIELD=VALUE: {raw}"))?;
    let name = canonical_field(name);
    let value = value.trim();
    if name.eq_ignore_ascii_case(field::ASSIGNEE) {
        let person = resolve_person(ctx, place, value)?;
        return Ok(FieldEdit::assignee(person));
    }
    if name.eq_ignore_ascii_case(field::TAGS) {
        let tags: Vec<String> = value.split([';', ',']).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).collect();
        return Ok(FieldEdit::tags(&tags));
    }
    if [field::DESCRIPTION, field::CRITERIA, field::REPRO].iter().any(|f| f.eq_ignore_ascii_case(&name)) {
        return Ok(FieldEdit::html(&name, &html_from_text(value)));
    }
    if [field::PRIORITY].iter().any(|f| f.eq_ignore_ascii_case(&name)) {
        let number = value.parse::<f64>().map_err(|_| format!("{name} needs a number"))?;
        return Ok(FieldEdit::new(&name, Some(FieldValue::Number(number))));
    }
    if [field::ESTIMATE, field::REMAINING, field::COMPLETED].iter().any(|f| f.eq_ignore_ascii_case(&name)) {
        if value.is_empty() {
            return Ok(FieldEdit::new(&name, None));
        }
        let hours = Hours::parse(value).ok_or_else(|| format!("{name} needs hours (for example 4 or 2.5)"))?;
        return Ok(FieldEdit::hours(&name, Some(hours)));
    }
    if [field::START, field::FINISH].iter().any(|f| f.eq_ignore_ascii_case(&name)) {
        if value.is_empty() {
            return Ok(FieldEdit::new(&name, None));
        }
        let day = Day::from_iso(value).ok_or_else(|| format!("{name} needs a date (YYYY-MM-DD)"))?;
        return Ok(FieldEdit::day(&name, Some(day)));
    }
    Ok(FieldEdit::text(&name, value))
}

fn parse_link_edit(raw: &str) -> Result<LinkEdit, String> {
    let (rel, value) = raw.split_once(':').ok_or_else(|| format!("link must be REL:ID: {raw}"))?;
    let id: u32 = value.parse().map_err(|_| format!("link ID is not a number: {value}"))?;
    let rel = match rel.to_ascii_lowercase().as_str() {
        "parent" => return Ok(LinkEdit::Parent(Some(id))),
        "related" => ItemRel::Related,
        "child" => ItemRel::Child,
        "predecessor" => ItemRel::Predecessor,
        "successor" => ItemRel::Successor,
        "duplicate" => ItemRel::Duplicate,
        "duplicate-of" | "duplicateof" => ItemRel::DuplicateOf,
        other => return Err(format!("unknown link relation {other}")),
    };
    Ok(LinkEdit::Item { rel, id })
}

fn read_description(text: Option<String>, file: Option<PathBuf>) -> Result<String, String> {
    match (text, file) {
        (_, Some(path)) => std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display())),
        (Some(text), None) => Ok(text),
        (None, None) => Err("a description is required (--description or --description-file)".into()),
    }
}

fn create(
    kind: String,
    title: String,
    description: Option<String>,
    description_file: Option<PathBuf>,
    parent: Option<u32>,
    assignee: Option<String>,
    acceptance: Option<String>,
    estimate: Option<String>,
    fields: Vec<String>,
    hyperlink: Vec<String>,
    ctx: &Context,
) -> Result<(), String> {
    let place = ctx.write_place(false)?;
    let description = read_description(description, description_file)?;
    let mut edits = Vec::new();
    if let Some(text) = acceptance {
        edits.push(FieldEdit::html(field::CRITERIA, &html_from_text(&text)));
    }
    if let Some(text) = estimate {
        let hours = Hours::parse(&text).ok_or("--estimate needs hours")?;
        edits.push(FieldEdit::hours(field::ESTIMATE, Some(hours)));
    }
    if let Some(text) = assignee {
        edits.push(FieldEdit::assignee(resolve_person(ctx, &place, &text)?));
    }
    for raw in &fields {
        edits.push(parse_field_edit(ctx, &place, raw)?);
    }
    let links: Vec<LinkEdit> = hyperlink.into_iter().map(|url| LinkEdit::Web { url, comment: String::new() }).collect();
    let item = NewItem { kind, title, description: html_from_text(&description), edits, parent, links };
    item.check().map_err(|e| write_error(e.into()))?;
    if ctx.format.json && ctx.options.dry_run {
        ctx.format.data(&json!({"dry_run": true, "writing_as": place.account, "item": item}))?;
        return Ok(());
    }
    ctx.format.line(&format!("Creating {} \"{}\" in {}/{} as {}", item.kind, item.title, place.org, place.project, place.account));
    if !ctx.confirm("Create this work item.")? {
        return Ok(());
    }
    let write = Write::Create { place, items: vec![item], before: Vec::new() };
    let receipt = ctx.write(&write).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

#[allow(clippy::too_many_arguments)]
fn update(
    id: String,
    title: Option<String>,
    state: Option<String>,
    assignee: Option<String>,
    fields: Vec<String>,
    parent: Option<u32>,
    no_parent: bool,
    hyperlink: Vec<String>,
    link: Vec<String>,
    ctx: &Context,
) -> Result<(), String> {
    let item = resolve_item(ctx, &id)?;
    let form = match ctx.read(&Read::Form(item.reference()))? {
        Data::Form(form) => *form,
        _ => return Err("the work item form could not be read".into()),
    };
    let place = ctx.write_place_for(&item.org, &item.project, false)?;
    let read_place = Project { org: item.org.clone(), project: item.project.clone(), account: item.account.clone() };
    let mut patch = ItemPatch::new(&form.item, &place.account);
    if let Some(title) = title {
        patch = patch.with(FieldEdit::text(field::TITLE, &title));
    }
    if let Some(state) = state {
        patch = patch.with(FieldEdit::text(field::STATE, &state));
    }
    if let Some(assignee) = assignee {
        patch = patch.with(FieldEdit::assignee(resolve_person(ctx, &read_place, &assignee)?));
    }
    for raw in &fields {
        patch = patch.with(parse_field_edit(ctx, &read_place, raw)?);
    }
    if let Some(parent) = parent {
        patch = patch.link(LinkEdit::Parent(Some(parent)));
    }
    if no_parent {
        patch = patch.link(LinkEdit::Parent(None));
    }
    for raw in &link {
        patch = patch.link(parse_link_edit(raw)?);
    }
    for url in hyperlink {
        patch = patch.link(LinkEdit::Web { url, comment: String::new() });
    }
    let review = patch.check(&form).map_err(|e| write_error(e.into()))?;
    if ctx.format.json && ctx.options.dry_run {
        ctx.format.data(&json!({"dry_run": true, "writing_as": place.account, "review": review.iter().map(|r| json!({"field": r.name, "old": r.old, "new": r.new})).collect::<Vec<_>>()}))?;
        return Ok(());
    }
    ctx.format.line(&format!("Writing as {} to {}", place.account, place.org));
    for row in &review {
        ctx.format.line(&format!("  {}: {} -> {}", row.name, row.old, row.new));
    }
    if !ctx.confirm("Apply this update.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::Update(patch)).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn comment(id: String, text: Option<String>, text_file: Option<PathBuf>, html: bool, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, &id)?;
    let place = ctx.write_place_for(&item.org, &item.project, false)?;
    let text = match (text, text_file) {
        (_, Some(path)) => std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?,
        (Some(text), None) => text,
        (None, None) => {
            use std::io::Read;
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input).map_err(|e| e.to_string())?;
            input
        }
    };
    let html = if html { text } else { html_from_text(&text) };
    if html.trim().is_empty() {
        return Err("the comment is empty".into());
    }
    ctx.format.line(&format!("Comment on item {} as {} to {}", item.id, place.account, place.org));
    if !ctx.confirm("Post this comment.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::Comment { spot: Spot { place, id: item.id }, html }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}


fn comment_text(text: Option<String>, text_file: Option<PathBuf>) -> Result<String, String> {
    match (text, text_file) {
        (_, Some(path)) => std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display())),
        (Some(text), None) => Ok(text),
        (None, None) => {
            use std::io::Read;
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input).map_err(|e| e.to_string())?;
            Ok(input)
        }
    }
}

fn edit_comment(id: String, comment_id: u32, text: Option<String>, text_file: Option<PathBuf>, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, &id)?;
    let form = match ctx.read(&Read::Form(item.reference()))? {
        Data::Form(form) => *form,
        _ => return Err("the work item form could not be read".into()),
    };
    let existing = form.comments.iter().find(|c| c.id == comment_id).ok_or_else(|| format!("comment {comment_id} was not found on item {}", item.id))?;
    let place = ctx.write_place_for(&item.org, &item.project, false)?;
    let html = html_from_text(&comment_text(text, text_file)?);
    ctx.format.line(&format!("Edit comment {comment_id} on item {} as {}", item.id, place.account));
    if !ctx.confirm("Save this comment edit.")? {
        return Ok(());
    }
    let receipt = ctx
        .write(&Write::EditComment { spot: Spot { place, id: item.id }, comment: comment_id, version: existing.version, html })
        .map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn delete_comment(id: String, comment_id: u32, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, &id)?;
    let place = ctx.write_place_for(&item.org, &item.project, false)?;
    ctx.format.line(&format!("Delete comment {comment_id} on item {} as {}", item.id, place.account));
    if !ctx.confirm("Delete this comment.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::DeleteComment { spot: Spot { place, id: item.id }, comment: comment_id }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn delete(id: String, confirm: Option<u32>, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, &id)?;
    if !ctx.options.dry_run && confirm != Some(item.id) {
        return Err(format!("deletion needs --confirm {}", item.id));
    }
    let place = ctx.write_place_for(&item.org, &item.project, false)?;
    ctx.format.line(&format!("Delete item {} \"{}\" from {}/{} to the Recycle Bin as {}", item.id, item.title, item.org, item.project, place.account));
    if confirm != Some(item.id) {
        return Ok(());
    }
    if !ctx.confirm("Delete this work item.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::Delete { spot: Spot { place, id: item.id }, rev: item.rev, typed: confirm.unwrap_or_default() }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn restore(id: String, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, &id).or_else(|_| -> Result<WorkItem, String> {
        // A deleted item may not be in the normal list; accept numeric IDs with explicit org/project.
        let number = id.parse::<u32>().map_err(|_| "restore needs a numeric ID".to_string())?;
        let org = ctx.org()?;
        let project = ctx.project(&org)?;
        Ok(WorkItem {
            org,
            project,
            account: ctx.options.account.clone().unwrap_or_default(),
            id: number,
            rev: 0,
            kind: String::new(),
            title: String::new(),
            state: String::new(),
            assigned_to: String::new(),
            iteration: String::new(),
            area: String::new(),
            tags: String::new(),
            priority: None,
            created: String::new(),
            changed: String::new(),
            description_html: String::new(),
            acceptance_html: String::new(),
            remaining_work: None,
            original_estimate: None,
            start_date: None,
            finish_date: None,
        })
    })?;
    let place = ctx.write_place_for(&item.org, &item.project, false)?;
    ctx.format.line(&format!("Restore item {} in {}/{} as {}", item.id, item.org, item.project, place.account));
    if !ctx.confirm("Restore this work item.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::Restore(Spot { place, id: item.id })).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn attach(id: String, files: Vec<PathBuf>, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, &id)?;
    let form = match ctx.read(&Read::Form(item.reference()))? {
        Data::Form(form) => *form,
        _ => return Err("the work item form could not be read".into()),
    };
    let place = ctx.write_place_for(&item.org, &item.project, false)?;
    let mut uploads = Vec::new();
    for path in &files {
        let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| format!("{} has no file name", path.display()))?.to_string();
        uploads.push(Upload { name, bytes: Arc::from(bytes), url: None });
    }
    for file in &uploads {
        ctx.format.line(&format!("Attach {} ({} bytes)", file.name, file.bytes.len()));
    }
    ctx.format.line(&format!("Attaching to item {} as {}", item.id, place.account));
    if !ctx.confirm("Attach these files.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::AttachFiles { spot: Spot { place, id: item.id }, rev: form.item.rev, files: uploads }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

fn download(id: String, name: Option<String>, out: Option<PathBuf>, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, &id)?;
    let form = match ctx.read(&Read::Form(item.reference()))? {
        Data::Form(form) => *form,
        _ => return Err("the work item form could not be read".into()),
    };
    let file = if let Some(name) = &name {
        form.files.iter().find(|f| f.name.eq_ignore_ascii_case(name)).ok_or_else(|| format!("item {} has no attachment named {name}", item.id))?
    } else if form.files.len() == 1 {
        &form.files[0]
    } else if form.files.is_empty() {
        return Err(format!("item {} has no attachments", item.id));
    } else {
        return Err("the item has several attachments; pass --name".into());
    };
    let place = Project { org: item.org.clone(), project: item.project.clone(), account: item.account.clone() };
    let bytes = match ctx.read(&Read::File { place, url: file.url.clone(), max_bytes: 60 * 1024 * 1024 })? {
        Data::File(bytes) => bytes,
        _ => return Err("unexpected file reply".into()),
    };
    if let Some(path) = out {
        std::fs::write(&path, &bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        if ctx.format.json {
            ctx.format.value(&json!({"item": item.id, "name": file.name, "bytes": bytes.len(), "path": path}));
        } else {
            ctx.format.line(&format!("Downloaded {} to {}", file.name, path.display()));
        }
    } else if ctx.format.json {
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        ctx.format.value(&json!({"item": item.id, "name": file.name, "bytes": bytes.len(), "content_base64": encoded}));
    } else {
        use std::io::Write;
        std::io::stdout().write_all(&bytes).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn history(id: &str, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, id)?;
    let found = ctx.found()?;
    let detail = load_item_detail_with(ctx.transport(), found, &item.reference())?;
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

#[allow(dead_code)]
fn _unused(_: &Path, _: &ItemRef, _: Option<Person>) {}
