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
use xtstack_core::model::{Hours, ItemRef, KindInfo, Person, Project, WorkItem};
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
            let args = ItemListArgs { all, open, state, kind, assignee, iteration, tags };
            list(args, query, search, top, ctx)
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

#[derive(Clone, Debug, Default)]
struct ItemListArgs {
    all: bool,
    open: bool,
    state: Vec<String>,
    kind: Vec<String>,
    assignee: Vec<String>,
    iteration: Vec<String>,
    tags: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ItemListFilters {
    all: bool,
    open: bool,
    state: Vec<String>,
    kind: Vec<String>,
    assignee: Vec<String>,
    iteration: Vec<String>,
    tags: Vec<String>,
}

/// Trim values, split comma-separated parts, drop empties and dedupe
/// case-insensitively, keeping the first spelling for ADO.
fn clean_filter_values(values: impl IntoIterator<Item = String>) -> Vec<String> {
    dedupe_filter_values(values.into_iter().flat_map(|value| {
        value
            .split(',')
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
    }))
}

fn dedupe_filter_values(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in values {
        if !out.iter().any(|seen| seen.eq_ignore_ascii_case(&value)) {
            out.push(value);
        }
    }
    out
}

fn iteration_path(project: &str, value: &str) -> String {
    if value.contains('\\') { value.to_string() } else { format!("{project}\\{value}") }
}

impl ItemListFilters {
    fn new(args: ItemListArgs, project: &str) -> Self {
        let iteration = dedupe_filter_values(clean_filter_values(args.iteration).into_iter().map(|value| iteration_path(project, &value)));
        Self {
            all: args.all,
            open: args.open,
            state: clean_filter_values(args.state),
            kind: clean_filter_values(args.kind),
            assignee: clean_filter_values(args.assignee),
            iteration,
            tags: clean_filter_values(args.tags),
        }
    }
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Join one filter kind's clauses with OR, parenthesising multi-value groups so
/// AND across different filter kinds keeps its meaning.
fn or_group(clauses: Vec<String>) -> Option<String> {
    match clauses.len() {
        0 => None,
        1 => clauses.into_iter().next(),
        _ => Some(format!("({})", clauses.join(" OR "))),
    }
}

/// Single value stays `FIELD = 'value'`; several values become `FIELD IN (...)`.
fn equals_clause(field: &str, values: &[String]) -> Option<String> {
    match values {
        [] => None,
        [one] => Some(format!("{field} = {}", quote(one))),
        many => Some(format!("{field} IN ({})", many.iter().map(|value| quote(value)).collect::<Vec<_>>().join(", "))),
    }
}

/// The WHERE clauses shared by every `item list` query, in filter order.
fn filter_clauses(filters: &ItemListFilters) -> Vec<String> {
    let mut clauses = vec!["[System.TeamProject] = @project".to_string()];
    let assignee: Vec<String> = filters
        .assignee
        .iter()
        .map(|name| if name.eq_ignore_ascii_case("@me") { "[System.AssignedTo] = @Me".to_string() } else { format!("[System.AssignedTo] = {}", quote(name)) })
        .collect();
    if let Some(clause) = or_group(assignee) {
        clauses.push(clause);
    } else if !filters.all {
        clauses.push("[System.AssignedTo] = @Me".into());
    }
    if let Some(clause) = equals_clause("[System.State]", &filters.state) {
        clauses.push(clause);
    } else if filters.open || !filters.all {
        clauses.push("[System.State] NOT IN ('Closed', 'Removed', 'Done', 'Completed', 'Cancelled')".into());
    }
    if let Some(clause) = equals_clause("[System.WorkItemType]", &filters.kind) {
        clauses.push(clause);
    }
    let iteration: Vec<String> = filters.iteration.iter().map(|path| format!("[System.IterationPath] = {}", quote(path))).collect();
    if let Some(clause) = or_group(iteration) {
        clauses.push(clause);
    }
    let tags: Vec<String> = filters.tags.iter().map(|tag| format!("[System.Tags] CONTAINS {}", quote(tag))).collect();
    if let Some(clause) = or_group(tags) {
        clauses.push(clause);
    }
    clauses
}

fn query_for(filters: &ItemListFilters) -> String {
    format!("SELECT [System.Id] FROM WorkItems WHERE {} ORDER BY [System.ChangedDate] DESC", filter_clauses(filters).join(" AND "))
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

fn validate_filters(ctx: &Context, place: &Project, filters: &ItemListFilters) -> Result<(), String> {
    if filters.state.is_empty() && filters.kind.is_empty() {
        return Ok(());
    }
    let kinds = match ctx.read(&Read::Kinds(place.clone())) {
        Ok(Data::Kinds(kinds)) => kinds,
        _ => return Ok(()),
    };
    validate_known_values(filters, &kinds, place)
}

fn validate_known_values(filters: &ItemListFilters, kinds: &[KindInfo], place: &Project) -> Result<(), String> {
    if kinds.is_empty() {
        return Ok(());
    }
    let mut names: Vec<String> = kinds.iter().map(|k| k.name.clone()).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    if let Some(kind) = filters.kind.iter().find(|kind| !kinds.iter().any(|k| k.name.eq_ignore_ascii_case(kind))) {
        return Err(format!("work item type {kind:?} is not valid for {}/{}; valid types: {}", place.org, place.project, names.join(", ")));
    }
    if !filters.state.is_empty() {
        let mut valid: Vec<String> = Vec::new();
        for name in kinds.iter().flat_map(|k| k.states.iter().map(|(s, _)| s.clone())) {
            if !valid.iter().any(|v| v.eq_ignore_ascii_case(&name)) {
                valid.push(name);
            }
        }
        if let Some(state) = filters.state.iter().find(|state| !valid.iter().any(|v| v.eq_ignore_ascii_case(state))) {
            valid.sort_by_key(|n| n.to_lowercase());
            return Err(format!("state {state:?} is not valid for {}/{}; valid states: {}", place.org, place.project, valid.join(", ")));
        }
    }
    Ok(())
}

fn list(
    args: ItemListArgs,
    query: Option<String>,
    search_words: Option<String>,
    top: Option<usize>,
    ctx: &Context,
) -> Result<(), String> {
    let place = ctx.place(false)?;
    let filters = ItemListFilters::new(args, &place.project);
    let found = ctx.found()?;
    let mut set = if let Some(words) = search_words {
        search_items_with(ctx.transport(), found, &place, &words)?
    } else {
        if query.is_none() {
            validate_filters(ctx, &place, &filters)?;
        }
        let wiql = query.unwrap_or_else(|| query_for(&filters));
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

#[cfg(test)]
mod tests {
    use super::*;

    const CLOSED: &str = "[System.State] NOT IN ('Closed', 'Removed', 'Done', 'Completed', 'Cancelled')";

    fn filters(args: ItemListArgs) -> ItemListFilters {
        ItemListFilters::new(args, "Alpha")
    }

    fn kinds() -> Vec<KindInfo> {
        let states = |names: &[&str]| names.iter().map(|name| ((*name).to_string(), "InProgress".to_string())).collect::<Vec<_>>();
        vec![
            KindInfo { name: "Task".into(), states: states(&["Active", "Resolved", "Closed"]), moves: Default::default(), fields: Vec::new() },
            KindInfo { name: "Bug".into(), states: states(&["Active", "Resolved", "Closed"]), moves: Default::default(), fields: Vec::new() },
            KindInfo { name: "User Story".into(), states: states(&["New", "Active", "Closed"]), moves: Default::default(), fields: Vec::new() },
        ]
    }

    fn place() -> Project {
        Project { org: "contoso".into(), project: "Alpha".into(), account: "me@example.com".into() }
    }

    #[test]
    fn repeated_and_comma_values_are_cleaned() {
        let parsed = filters(ItemListArgs {
            state: vec![" Active ".into(), "Resolved,Active".into(), " , ".into()],
            kind: vec!["Bug, task".into(), "BUG".into()],
            assignee: vec![" Alice ".into(), "alice, Bob".into()],
            iteration: vec!["Sprint 1".into(), "Alpha\\Sprint 2, Sprint 1".into()],
            tags: vec![" backend ".into(), "api,backend".into()],
            ..ItemListArgs::default()
        });
        assert_eq!(parsed.state, ["Active", "Resolved"], "trim, split, drop empties, dedupe case-insensitively keeping first casing");
        assert_eq!(parsed.kind, ["Bug", "task"]);
        assert_eq!(parsed.assignee, ["Alice", "Bob"]);
        assert_eq!(parsed.iteration, ["Alpha\\Sprint 1", "Alpha\\Sprint 2"], "each short iteration name gets the project prefix");
        assert_eq!(parsed.tags, ["backend", "api"]);
    }

    #[test]
    fn default_filters_keep_my_open_items() {
        let default = filters(ItemListArgs::default());
        assert_eq!(
            filter_clauses(&default),
            ["[System.TeamProject] = @project", "[System.AssignedTo] = @Me", CLOSED]
        );
        assert_eq!(
            query_for(&default),
            format!(
                "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND [System.AssignedTo] = @Me AND {CLOSED} ORDER BY [System.ChangedDate] DESC"
            )
        );
    }

    #[test]
    fn all_and_open_keep_their_existing_defaults() {
        let all = filters(ItemListArgs { all: true, ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&all), ["[System.TeamProject] = @project"], "--all drops both the @Me and closed-state defaults");

        let all_open = filters(ItemListArgs { all: true, open: true, ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&all_open), ["[System.TeamProject] = @project", CLOSED], "--open still excludes closed items with --all");

        let open = filters(ItemListArgs { open: true, ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&open), ["[System.TeamProject] = @project", "[System.AssignedTo] = @Me", CLOSED]);

        let explicit = filters(ItemListArgs { open: true, all: true, state: vec!["Closed".into()], ..ItemListArgs::default() });
        assert_eq!(
            filter_clauses(&explicit),
            ["[System.TeamProject] = @project", "[System.State] = 'Closed'"],
            "explicit --state overrides the open/closed default"
        );
    }

    #[test]
    fn explicit_assignees_replace_the_me_default() {
        let one = filters(ItemListArgs { assignee: vec!["Alice".into()], ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&one), ["[System.TeamProject] = @project", "[System.AssignedTo] = 'Alice'", CLOSED]);
        assert!(!query_for(&one).contains("@Me"), "an explicit assignee must not also require @Me");

        let two = filters(ItemListArgs { assignee: vec!["Alice".into(), "Bob".into()], ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&two)[1], "([System.AssignedTo] = 'Alice' OR [System.AssignedTo] = 'Bob')");
        assert!(!query_for(&two).contains("@Me"));

        let with_me = filters(ItemListArgs { assignee: vec!["@me".into(), "Alice".into()], ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&with_me)[1], "([System.AssignedTo] = @Me OR [System.AssignedTo] = 'Alice')");

        let all_only = filters(ItemListArgs { all: true, ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&all_only), ["[System.TeamProject] = @project"]);

        let all_person = filters(ItemListArgs { all: true, assignee: vec!["Alice".into()], ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&all_person), ["[System.TeamProject] = @project", "[System.AssignedTo] = 'Alice'"]);

        let all_me = filters(ItemListArgs { all: true, assignee: vec!["@ME".into()], ..ItemListArgs::default() });
        assert_eq!(filter_clauses(&all_me), ["[System.TeamProject] = @project", "[System.AssignedTo] = @Me"]);
    }

    #[test]
    fn multiple_states_and_types_use_in_groups() {
        let single = filters(ItemListArgs { state: vec!["Active".into()], kind: vec!["Task".into()], ..ItemListArgs::default() });
        assert_eq!(
            filter_clauses(&single),
            ["[System.TeamProject] = @project", "[System.AssignedTo] = @Me", "[System.State] = 'Active'", "[System.WorkItemType] = 'Task'"],
            "single values stay SQL-equivalent to before"
        );

        let many = filters(ItemListArgs {
            state: vec!["Active".into(), "Resolved".into()],
            kind: vec!["Task".into(), "Bug".into()],
            ..ItemListArgs::default()
        });
        assert_eq!(
            filter_clauses(&many),
            [
                "[System.TeamProject] = @project",
                "[System.AssignedTo] = @Me",
                "[System.State] IN ('Active', 'Resolved')",
                "[System.WorkItemType] IN ('Task', 'Bug')",
            ]
        );
    }

    #[test]
    fn multiple_iterations_and_tags_combine_with_or_inside_and() {
        let single = filters(ItemListArgs {
            iteration: vec!["Sprint 1".into()],
            tags: vec!["backend".into()],
            ..ItemListArgs::default()
        });
        assert_eq!(
            filter_clauses(&single),
            [
                "[System.TeamProject] = @project",
                "[System.AssignedTo] = @Me",
                CLOSED,
                "[System.IterationPath] = 'Alpha\\Sprint 1'",
                "[System.Tags] CONTAINS 'backend'",
            ],
            "single iteration short name gets the project prefix and single tags keep CONTAINS"
        );

        let many = filters(ItemListArgs {
            state: vec!["Active".into(), "Resolved".into()],
            kind: vec!["Task".into()],
            iteration: vec!["Sprint 1".into(), "Alpha\\Sprint 2".into()],
            tags: vec!["backend".into(), "api".into()],
            ..ItemListArgs::default()
        });
        assert_eq!(
            filter_clauses(&many),
            [
                "[System.TeamProject] = @project",
                "[System.AssignedTo] = @Me",
                "[System.State] IN ('Active', 'Resolved')",
                "[System.WorkItemType] = 'Task'",
                "([System.IterationPath] = 'Alpha\\Sprint 1' OR [System.IterationPath] = 'Alpha\\Sprint 2')",
                "([System.Tags] CONTAINS 'backend' OR [System.Tags] CONTAINS 'api')",
            ],
            "OR within a filter kind, AND across filter kinds"
        );
    }

    #[test]
    fn apostrophes_are_quoted_in_every_filter() {
        let quoted = filters(ItemListArgs {
            assignee: vec!["O'Brien".into(), "D'Angelo".into()],
            state: vec!["O'Brien's".into()],
            kind: vec!["D'Task".into()],
            iteration: vec!["Sprint '1'".into()],
            tags: vec!["team's".into()],
            ..ItemListArgs::default()
        });
        let clauses = filter_clauses(&quoted);
        assert_eq!(clauses[1], "([System.AssignedTo] = 'O''Brien' OR [System.AssignedTo] = 'D''Angelo')");
        assert_eq!(clauses[2], "[System.State] = 'O''Brien''s'");
        assert_eq!(clauses[3], "[System.WorkItemType] = 'D''Task'");
        assert_eq!(clauses[4], "[System.IterationPath] = 'Alpha\\Sprint ''1'''");
        assert_eq!(clauses[5], "[System.Tags] CONTAINS 'team''s'");
    }

    #[test]
    fn every_invalid_state_and_type_value_is_reported_with_valid_options() {
        let kinds = kinds();
        let place = place();

        let bad_state = filters(ItemListArgs { state: vec!["Active".into(), "Bogus".into()], ..ItemListArgs::default() });
        let error = validate_known_values(&bad_state, &kinds, &place).unwrap_err();
        assert_eq!(error, "state \"Bogus\" is not valid for contoso/Alpha; valid states: Active, Closed, New, Resolved");

        let bad_kind = filters(ItemListArgs { kind: vec!["Task".into(), "Bogus".into()], ..ItemListArgs::default() });
        let error = validate_known_values(&bad_kind, &kinds, &place).unwrap_err();
        assert_eq!(error, "work item type \"Bogus\" is not valid for contoso/Alpha; valid types: Bug, Task, User Story");

        let good = filters(ItemListArgs {
            state: vec!["active".into(), "RESOLVED".into()],
            kind: vec!["task".into(), "BUG".into()],
            ..ItemListArgs::default()
        });
        assert!(validate_known_values(&good, &kinds, &place).is_ok(), "validation is case-insensitive for every value");

        let values_only = filters(ItemListArgs { assignee: vec!["Alice".into()], tags: vec!["x".into()], ..ItemListArgs::default() });
        assert!(validate_known_values(&values_only, &kinds, &place).is_ok());
        assert!(validate_known_values(&values_only, &[], &place).is_ok());
        assert!(
            validate_known_values(&bad_state, &[], &place).is_ok(),
            "an unreadable or empty kinds reply leaves filter validation off, as before"
        );
    }
}
