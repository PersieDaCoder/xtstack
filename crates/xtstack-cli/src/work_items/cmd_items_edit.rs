use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine;
use serde_json::json;
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::data::write_dispatch::Write;
use xtstack_core::data::write_edits::{FieldEdit, FieldValue, ItemPatch, ItemRel, LinkEdit, NewItem, Spot, Upload, field};
use xtstack_core::dates::Day;
use xtstack_core::model::{Hours, Person, Project, WorkItem};

use crate::context::Context;
use crate::output::write_receipts::{html_from_text, write_error, write_ok};
use crate::work_items::cmd_items::resolve_item;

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
    if let Ok(Data::People(people)) = data
        && let Some(person) = people.iter().find(|p| p.unique.eq_ignore_ascii_case(wanted) || p.name.eq_ignore_ascii_case(wanted))
    {
        return Ok(Some(person.clone()));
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
        return Ok(FieldEdit::html(&name, &html_from_text(&place.org, value)?));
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn create(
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
        edits.push(FieldEdit::html(field::CRITERIA, &html_from_text(&place.org, &text)?));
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
    let item = NewItem { kind, title, description: html_from_text(&place.org, &description)?, edits, parent, links };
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
pub(crate) fn update(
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

pub(crate) fn comment(id: String, text: Option<String>, text_file: Option<PathBuf>, html: bool, ctx: &Context) -> Result<(), String> {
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
    let html = if html { text } else { html_from_text(&place.org, &text)? };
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

pub(crate) fn edit_comment(
    id: String,
    comment_id: u32,
    text: Option<String>,
    text_file: Option<PathBuf>,
    ctx: &Context,
) -> Result<(), String> {
    let item = resolve_item(ctx, &id)?;
    let form = match ctx.read(&Read::Form(item.reference()))? {
        Data::Form(form) => *form,
        _ => return Err("the work item form could not be read".into()),
    };
    let existing = form
        .comments
        .iter()
        .find(|c| c.id == comment_id)
        .ok_or_else(|| format!("comment {comment_id} was not found on item {}", item.id))?;
    let place = ctx.write_place_for(&item.org, &item.project, false)?;
    let html = html_from_text(&place.org, &comment_text(text, text_file)?)?;
    ctx.format.line(&format!("Edit comment {comment_id} on item {} as {}", item.id, place.account));
    if !ctx.confirm("Save this comment edit.")? {
        return Ok(());
    }
    let receipt = ctx
        .write(&Write::EditComment { spot: Spot { place, id: item.id }, comment: comment_id, version: existing.version, html })
        .map_err(write_error)?;
    write_ok(ctx, &receipt)
}

pub(crate) fn delete_comment(id: String, comment_id: u32, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, &id)?;
    let place = ctx.write_place_for(&item.org, &item.project, false)?;
    ctx.format.line(&format!("Delete comment {comment_id} on item {} as {}", item.id, place.account));
    if !ctx.confirm("Delete this comment.")? {
        return Ok(());
    }
    let receipt = ctx.write(&Write::DeleteComment { spot: Spot { place, id: item.id }, comment: comment_id }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

pub(crate) fn delete(id: String, confirm: Option<u32>, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, &id)?;
    if !ctx.options.dry_run && confirm != Some(item.id) {
        return Err(format!("deletion needs --confirm {}", item.id));
    }
    let place = ctx.write_place_for(&item.org, &item.project, false)?;
    ctx.format.line(&format!(
        "Delete item {} \"{}\" from {}/{} to the Recycle Bin as {}",
        item.id, item.title, item.org, item.project, place.account
    ));
    if confirm != Some(item.id) {
        return Ok(());
    }
    if !ctx.confirm("Delete this work item.")? {
        return Ok(());
    }
    let receipt = ctx
        .write(&Write::Delete { spot: Spot { place, id: item.id }, rev: item.rev, typed: confirm.unwrap_or_default() })
        .map_err(write_error)?;
    write_ok(ctx, &receipt)
}

pub(crate) fn restore(id: String, ctx: &Context) -> Result<(), String> {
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

pub(crate) fn attach(id: String, files: Vec<PathBuf>, ctx: &Context) -> Result<(), String> {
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
    let receipt =
        ctx.write(&Write::AttachFiles { spot: Spot { place, id: item.id }, rev: form.item.rev, files: uploads }).map_err(write_error)?;
    write_ok(ctx, &receipt)
}

pub(crate) fn download(id: String, name: Option<String>, out: Option<PathBuf>, ctx: &Context) -> Result<(), String> {
    let item = resolve_item(ctx, &id)?;
    let form = match ctx.read(&Read::Form(item.reference()))? {
        Data::Form(form) => *form,
        _ => return Err("the work item form could not be read".into()),
    };
    let file = if let Some(name) = &name {
        form.files
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("item {} has no attachment named {name}", item.id))?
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
