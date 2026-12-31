use std::io::{IsTerminal, Read};
use std::time::SystemTime;

use clap::Subcommand;
use serde_json::{Value, json};
use xtstack_core::accounts::account_book::{Book, Holder, Place, token_page};
use xtstack_core::accounts::account_desk::{Done, Order};
use xtstack_core::accounts::credentials::Secret;
use xtstack_core::connectors::provider::Provider;
use xtstack_core::dates::{local_iso, utc};

use crate::context::{Context, normalise_org, trouble_text};
use crate::output::output_format::text_columns;

#[derive(Subcommand, Debug)]
pub enum AuthCmd {
    /// Add or replace an account with a token. --org names the service: contoso, github:owner/repo,
    /// gitlab:host/group/repo, jira:host/KEY, or a web address. Jira also needs --account <email>
    Login {
        /// Additional Azure DevOps projects (comma separated or repeated)
        #[arg(long = "projects", value_delimiter = ',')]
        projects: Vec<String>,
        /// Read the token from standard input
        #[arg(long)]
        pat_stdin: bool,
        /// Expiry date of the token (YYYY-MM-DD)
        #[arg(long)]
        expires: Option<String>,
    },
    /// List accounts and project routes
    List,
    /// Show who the stored token signs in as
    Whoami,
    /// Test the stored token and project access again
    Check,
    /// Enable an account
    Enable,
    /// Disable an account without removing its token
    Disable,
    /// Remove an account, and delete its token when no other repository uses it
    Remove,
    /// Import old PATs from ~/.config/xp-kb/ado-credentials.json
    Import,
    /// Set the work and code account for a project
    Route {
        /// Account that writes work items
        #[arg(long)]
        work: Option<String>,
        /// Account that writes pull requests
        #[arg(long)]
        code: Option<String>,
    },
    /// Add a project, or a repository such as --org github:owner/repo, using a stored token
    AddProject {
        /// Project name (Azure DevOps)
        #[arg(long)]
        name: Option<String>,
    },
    /// Remove a project or a repository, with its route and access entries
    DropProject {
        /// Project name
        #[arg(long)]
        name: Option<String>,
    },
    /// Write, read and delete a dummy secret in the system credential store
    KeychainSmoke,
}

fn stamp() -> String {
    utc(SystemTime::now())
}

fn read_pat(pat_stdin: bool, service: Provider) -> Result<String, String> {
    let token = service.token_name();
    if pat_stdin || !std::io::stdin().is_terminal() {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).map_err(|e| e.to_string())?;
        let text = text.trim().trim_matches('\r').to_string();
        if text.is_empty() {
            return Err(format!("the {token} from standard input is empty"));
        }
        return Ok(text);
    }
    let text = rpassword::prompt_password(format!("{} {token}: ", service.name())).map_err(|e| e.to_string())?;
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err(format!("the {token} is empty"));
    }
    Ok(text)
}

fn book_json(book: &Book) -> Value {
    let holders: Vec<Value> = book
        .holders
        .iter()
        .map(|h| {
            let access: Vec<Value> = h
                .access
                .iter()
                .map(|a| json!({"project": a.project, "work": a.work.reach.name(), "code": a.code.reach.name(), "build": a.build.reach.name(), "notes": [a.work.note, a.code.note, a.build.note]}))
                .collect();
            json!({"org": h.org, "account": h.account, "display_name": h.display_name, "expires": h.expires, "enabled": h.enabled, "checked": h.checked, "listing": h.listing.reach.name(), "access": access})
        })
        .collect();
    let places: Vec<Value> = book
        .places
        .iter()
        .map(|p| json!({"org": p.org, "project": p.project, "work": p.work, "code": p.code, "confirmed": p.confirmed}))
        .collect();
    json!({"holders": holders, "places": places, "imported": book.imported})
}

fn print_book(book: &Book, ctx: &Context, notes: &[String]) {
    if ctx.format.json {
        ctx.format.value(&book_json(book));
        return;
    }
    let rows: Vec<Vec<String>> = book
        .holders
        .iter()
        .map(|h| {
            vec![
                h.org.clone(),
                h.account.clone(),
                h.display_name.clone(),
                if h.enabled { "enabled".into() } else { "disabled".into() },
                h.expires.clone().unwrap_or_else(|| "-".into()),
                local_iso(&h.checked),
            ]
        })
        .collect();
    if rows.is_empty() {
        ctx.format.line("No accounts yet. Add one with `xtstack auth login --org <org>`.");
    } else {
        ctx.format.line_always(&text_columns(&rows, &["ORG", "ACCOUNT", "NAME", "STATE", "EXPIRES", "CHECKED"]));
    }
    if !book.places.is_empty() && !ctx.format.quiet {
        let routes: Vec<Vec<String>> = book
            .places
            .iter()
            .map(|p| {
                vec![
                    p.org.clone(),
                    p.project.clone(),
                    p.work.clone().unwrap_or_else(|| "-".into()),
                    p.code.clone().unwrap_or_else(|| "-".into()),
                    if p.confirmed { "yes".into() } else { "no".into() },
                ]
            })
            .collect();
        ctx.format.line_always(&text_columns(&routes, &["ORG", "PROJECT", "WORK", "CODE", "CONFIRMED"]));
    }
    for note in notes {
        ctx.format.line(note);
    }
}

fn selected_account(ctx: &Context, org: &str) -> Result<String, String> {
    if let Some(account) = ctx.options.account.clone().filter(|a| !a.is_empty()) {
        return Ok(account);
    }
    let (book, _, _) = ctx.book()?;
    let accounts = book.holders.iter().filter(|h| h.org.eq_ignore_ascii_case(org) && h.enabled).map(|h| h.account.clone()).collect();
    only_account(accounts, org)
}

/// The account whose stored token can read `org`, which may be a repository that is not added yet.
fn token_account(ctx: &Context, org: &str) -> Result<String, String> {
    match ctx.options.account.clone().filter(|a| !a.is_empty()) {
        Some(account) => Ok(account),
        None => only_account(ctx.book()?.0.accounts_for(org), org),
    }
}

fn only_account(mut accounts: Vec<String>, org: &str) -> Result<String, String> {
    accounts.sort_by_key(|a| a.to_lowercase());
    accounts.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    match accounts.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(format!("no enabled account on {org}; pass --account or add one with `xtstack auth login`")),
        _ => Err(format!("several accounts on {org} ({}); pass --account", accounts.join(", "))),
    }
}

pub fn run(command: AuthCmd, ctx: &Context) -> Result<(), String> {
    match command {
        AuthCmd::Login { projects, pat_stdin, expires } => login(projects, pat_stdin, expires, ctx),
        AuthCmd::List => {
            let (book, notes, can_import) = ctx.book()?;
            print_book(&book, ctx, &notes);
            if can_import {
                ctx.format.line("Old PATs can be imported with `xtstack auth import`.");
            }
            Ok(())
        }
        AuthCmd::Whoami => whoami(ctx),
        AuthCmd::Check => check(ctx),
        AuthCmd::Enable => enable(true, ctx),
        AuthCmd::Disable => enable(false, ctx),
        AuthCmd::Remove => remove(ctx),
        AuthCmd::Import => import(ctx),
        AuthCmd::Route { work, code } => route(work, code, ctx),
        AuthCmd::AddProject { name } => add_project(name, ctx),
        AuthCmd::DropProject { name } => drop_project(name, ctx),
        AuthCmd::KeychainSmoke => smoke(ctx),
    }
}

fn login(projects: Vec<String>, pat_stdin: bool, expires: Option<String>, ctx: &Context) -> Result<(), String> {
    let org = normalise_org(ctx.options.org.as_ref().ok_or("--org is required for login")?)?;
    let service = Provider::of(&org);
    if service != Provider::AzureDevOps && !projects.is_empty() {
        return Err(format!("--projects works with Azure DevOps only. Use `xtstack auth add-project` for each {}.", service.space_name()));
    }
    if service == Provider::Jira && ctx.options.account.is_none() {
        return Err("Jira signs in with an email and a token: pass --account with the email of the Atlassian account".into());
    }
    let pat = read_pat(pat_stdin, service)?;
    let token = Secret::new(pat.clone());
    let expect = ctx.options.account.clone();
    let first = match ctx
        .desk
        .run(Order::Verify { org: org.clone(), projects: only_project(ctx, &org)?, token: Some(token.clone()), expect: expect.clone() })
        .map_err(trouble_text)?
    {
        Done::Verdict(verdict) => verdict,
        _ => return Err("unexpected verify reply".into()),
    };
    let mut picked: Vec<String> = Vec::new();
    if let Some(project) = &ctx.options.project {
        picked.push(project.clone());
    }
    picked.extend(projects);
    if picked.is_empty() {
        picked = first.projects.clone();
    }
    if picked.is_empty() {
        return Err(format!("organization {org} has no projects for this account"));
    }
    for project in &mut picked {
        if let Some(name) = first.projects.iter().find(|p| p.eq_ignore_ascii_case(project)) {
            project.clone_from(name);
        }
    }
    picked.sort_by_key(|p| p.to_lowercase());
    picked.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    let verdict = if picked.len() == 1 && first.access.first().is_some_and(|a| a.project.eq_ignore_ascii_case(&picked[0])) {
        first
    } else {
        match ctx
            .desk
            .run(Order::Verify {
                org: org.clone(),
                projects: picked.clone(),
                token: Some(token.clone()),
                expect: Some(first.account.clone()),
            })
            .map_err(trouble_text)?
        {
            Done::Verdict(verdict) => verdict,
            _ => return Err("unexpected verify reply".into()),
        }
    };
    if let Some(day) = &expires
        && xtstack_core::dates::Day::from_iso(day).is_none()
    {
        return Err(format!("--expires {day} is not a date (YYYY-MM-DD)"));
    }
    let (book, _, _) = ctx.book()?;
    let expires = expires.or_else(|| book.token_expiry(&verdict.org, &verdict.account));
    let holder = book.holder_after(&verdict, expires.clone(), &stamp());
    let mut with_holder = book.clone();
    with_holder.put(holder.clone(), Vec::new());
    let places: Vec<Place> = picked.iter().map(|project| Place { confirmed: true, ..with_holder.suggest(&org, project) }).collect();
    let saved = ctx.desk.run(Order::Save { holder, places, token: Some(token) }).map_err(trouble_text)?;
    let Done::Book { book, notes, .. } = saved else { return Err("unexpected save reply".into()) };
    let projects: Vec<String> = book.holders.iter().find(|h| h.is(&org, &verdict.account)).map(|h| h.projects()).unwrap_or_default();
    if ctx.format.json {
        ctx.format.value(&json!({"org": org, "account": verdict.account, "display_name": verdict.display_name, "expires": expires, "projects": projects, "notes": notes, "pat_page": token_page(&org)}));
    } else {
        if service == Provider::AzureDevOps {
            ctx.format.line(&format!("Saved PAT for {} on {} ({} projects).", verdict.account, org, projects.len()));
        } else {
            ctx.format.line(&format!("Saved the token for {} on {org}.", verdict.account));
        }
        let others = other_places(&book, &org, &verdict.account);
        if !others.is_empty() {
            ctx.format.line(&format!("The new token is also for {others}."));
        }
        for note in notes {
            ctx.format.line(&note);
        }
    }
    Ok(())
}

/// Elsewhere than in Azure DevOps the address names the one project, so the first test covers it.
fn only_project(ctx: &Context, org: &str) -> Result<Vec<String>, String> {
    if Provider::of(org) == Provider::AzureDevOps { Ok(Vec::new()) } else { ctx.project(org).map(|project| vec![project]) }
}

/// The other repositories that use the token of this account.
fn other_places(book: &Book, org: &str, account: &str) -> String {
    book.sharers(org, account).iter().map(|h| h.org.as_str()).collect::<Vec<_>>().join(", ")
}

/// What happens with the token when this account goes.
fn token_fate(book: &Book, org: &str, account: &str) -> String {
    let others = other_places(book, org, account);
    if others.is_empty() {
        format!("and delete its stored {}", Provider::of(org).token_name())
    } else {
        format!("but keep its token, because {others} also uses it")
    }
}

fn whoami(ctx: &Context) -> Result<(), String> {
    let org = ctx.org()?;
    let account = Some(selected_account(ctx, &org)?);
    let projects = only_project(ctx, &org)?;
    match ctx.desk.run(Order::Verify { org, projects, token: None, expect: account }).map_err(trouble_text)? {
        Done::Verdict(v) => {
            if ctx.format.json {
                ctx.format.value(&json!({"org": v.org, "account": v.account, "display_name": v.display_name, "id": v.id, "projects": v.projects, "listing": v.listing.reach.name()}));
            } else {
                ctx.format.line(&format!("{} ({}) on {}", v.account, v.display_name, v.org));
            }
            Ok(())
        }
        _ => Err("unexpected verify reply".into()),
    }
}

fn check(ctx: &Context) -> Result<(), String> {
    let org = ctx.org()?;
    let account = selected_account(ctx, &org)?;
    match ctx.desk.run(Order::Check { org: org.clone(), account: account.clone() }).map_err(trouble_text)? {
        Done::Book { book, notes, .. } => {
            let holder = book.holder(&org, &account);
            if ctx.format.json {
                let value = holder.map(|h| {
                    json!({
                        "org": h.org, "account": h.account, "display_name": h.display_name, "expires": h.expires, "checked": h.checked,
                        "listing": h.listing.reach.name(), "listing_note": h.listing.note,
                        "access": h.access.iter().map(|a| json!({"project": a.project, "work": a.work.reach.name(), "code": a.code.reach.name(), "build": a.build.reach.name(), "notes": [a.work.note, a.code.note, a.build.note]})).collect::<Vec<_>>()
                    })
                });
                ctx.format.value(&value.unwrap_or(Value::Null));
            } else if let Some(h) = holder {
                ctx.format.line(&format!(
                    "{} on {}: project list {}, last check {}",
                    h.account,
                    h.org,
                    h.listing.reach.name(),
                    local_iso(&h.checked)
                ));
                for a in &h.access {
                    ctx.format.line(&format!(
                        "  {}: work {}, code {}, build {}",
                        a.project,
                        a.work.reach.name(),
                        a.code.reach.name(),
                        a.build.reach.name()
                    ));
                    for note in [&a.work.note, &a.code.note, &a.build.note].into_iter().filter(|n| !n.is_empty()) {
                        ctx.format.line(&format!("    {note}"));
                    }
                }
            }
            for note in notes {
                ctx.format.line(&note);
            }
            Ok(())
        }
        _ => Err("unexpected check reply".into()),
    }
}

fn enable(on: bool, ctx: &Context) -> Result<(), String> {
    let org = ctx.org()?;
    let account = selected_account(ctx, &org)?;
    let saved = ctx.desk.run(Order::Enable { org, account, on }).map_err(trouble_text)?;
    let Done::Book { book, notes, .. } = saved else { return Err("unexpected reply".into()) };
    print_book(&book, ctx, &notes);
    Ok(())
}

fn remove(ctx: &Context) -> Result<(), String> {
    let org = ctx.org()?;
    let account = selected_account(ctx, &org)?;
    let (book, _, _) = ctx.book()?;
    if !ctx.confirm(&format!("Remove {account} on {org} {}.", token_fate(&book, &org, &account)))? {
        return Ok(());
    }
    let saved = ctx.desk.run(Order::Remove { org, account }).map_err(trouble_text)?;
    let Done::Book { book, notes, .. } = saved else { return Err("unexpected reply".into()) };
    print_book(&book, ctx, &notes);
    Ok(())
}

fn import(ctx: &Context) -> Result<(), String> {
    match ctx.desk.run(Order::Import).map_err(trouble_text)? {
        Done::Book { book, notes, .. } => {
            print_book(&book, ctx, &notes);
            Ok(())
        }
        _ => Err("unexpected import reply".into()),
    }
}

fn route(work: Option<String>, code: Option<String>, ctx: &Context) -> Result<(), String> {
    let org = ctx.org()?;
    let project = ctx.project(&org)?;
    let (book, _, _) = ctx.book()?;
    let mut place = book.place(&org, &project).cloned().unwrap_or(Place {
        org: org.clone(),
        project: project.clone(),
        work: None,
        code: None,
        confirmed: false,
    });
    if let Some(work) = work {
        place.work = Some(work);
    }
    if let Some(code) = code {
        place.code = Some(code);
    }
    if place.work.is_none() && place.code.is_none() {
        return Err("pass --work and/or --code".into());
    }
    place.confirmed = true;
    let saved = ctx.desk.run(Order::Route(place)).map_err(trouble_text)?;
    let Done::Book { book, notes, .. } = saved else { return Err("unexpected reply".into()) };
    print_book(&book, ctx, &notes);
    Ok(())
}

fn named_project(name: Option<String>, org: &str, ctx: &Context) -> Result<String, String> {
    if Provider::of(org) != Provider::AzureDevOps {
        return ctx.project(org);
    }
    name.or_else(|| ctx.options.project.clone()).ok_or_else(|| "--project is required".into())
}

fn add_project(name: Option<String>, ctx: &Context) -> Result<(), String> {
    let org = ctx.org()?;
    let account = token_account(ctx, &org)?;
    let project = named_project(name, &org, ctx)?;
    let verify = match ctx
        .desk
        .run(Order::Verify { org: org.clone(), projects: vec![project.clone()], token: None, expect: Some(account.clone()) })
        .map_err(trouble_text)?
    {
        Done::Verdict(verdict) => verdict,
        _ => return Err("unexpected verify reply".into()),
    };
    let (book, _, _) = ctx.book()?;
    let old_expires = book.token_expiry(&org, &account);
    let holder = book.holder_after(&verify, old_expires, &stamp());
    let mut with_holder = book.clone();
    with_holder.put(holder.clone(), Vec::new());
    let place = Place { confirmed: true, ..with_holder.suggest(&org, &project) };
    let saved = ctx.desk.run(Order::Save { holder, places: vec![place], token: None }).map_err(trouble_text)?;
    let Done::Book { book, notes, .. } = saved else { return Err("unexpected reply".into()) };
    print_book(&book, ctx, &notes);
    Ok(())
}

fn drop_project(name: Option<String>, ctx: &Context) -> Result<(), String> {
    let org = ctx.org()?;
    let project = named_project(name, &org, ctx)?;
    let what = if Provider::of(&org) == Provider::AzureDevOps {
        format!("Remove project {org}/{project} from routes and account access.")
    } else {
        let (book, _, _) = ctx.book()?;
        let here: Vec<&Holder> = book.holders.iter().filter(|h| h.org.eq_ignore_ascii_case(&org)).collect();
        let fates: Vec<String> =
            here.iter().map(|h| format!("Remove {} on {org} {}.", h.account, token_fate(&book, &org, &h.account))).collect();
        fates.join(" ")
    };
    if what.is_empty() {
        return Err(format!("{org} is not configured"));
    }
    if !ctx.confirm(&what)? {
        return Ok(());
    }
    let saved = ctx.desk.run(Order::DropProject { org, project }).map_err(trouble_text)?;
    let Done::Book { book, notes, .. } = saved else { return Err("unexpected reply".into()) };
    print_book(&book, ctx, &notes);
    Ok(())
}

fn smoke(ctx: &Context) -> Result<(), String> {
    xtstack_platform::keychain_smoke()?;
    if ctx.format.json {
        ctx.format.value(&json!({"ok": true}));
    } else if !ctx.format.quiet {
        println!("keychain smoke: ok");
    }
    Ok(())
}
