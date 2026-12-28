use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind as Io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use serde_json::{Value, json};
use url::Url;

use crate::client::Transport;
use crate::credentials::{Acting, STORE, Connection, Import, Secret, acting, import, project_name};
use crate::live::{Data, Read, Verdict, projects_with_pull_requests, read_with, verify_with};
use crate::store::{add_line, write_whole};
use crate::write::{Receipt, Row, Write, WriteError, write_with};

pub const SCOPES: [(&str, &str, &str); 5] = [
    ("Work Items", "Read & write", "My work, Sprint, Query"),
    ("Code", "Read & write", "Pull requests"),
    ("Build", "Read", "Pull request checks"),
    ("Identity", "Read", "The name of the account"),
    ("Project and Team", "Read", "The list of projects and teams"),
];

const NAME_LIMIT: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub org: String,
    pub project: Option<String>,
}

pub fn parse_address(text: &str) -> Result<Address, &'static str> {
    const OTHER: &str = "This is not an Azure DevOps address. Use https://dev.azure.com/ and the organization name.";
    const NAME: &str = "An organization name has letters, digits and hyphens only.";
    const LONG: &str = "An organization name has 50 characters at most. Do not type the PAT here.";
    let text = text.trim();
    let lower = text.to_lowercase();
    let (org, mut rest) = if text.contains("://") || lower.starts_with("dev.azure.com") || lower.contains(".visualstudio.com") {
        let full = if text.contains("://") { text.to_owned() } else { format!("https://{text}") };
        let url = Url::parse(&full).map_err(|_| OTHER)?;
        let host = url.host_str().unwrap_or_default().to_lowercase();
        let mut parts: Vec<String> = url.path().split('/').filter(|p| !p.is_empty()).map(decode).collect();
        if host == "dev.azure.com" {
            if parts.is_empty() {
                return Err("The address has no organization name.");
            }
            let org = parts.remove(0);
            (org, parts)
        } else if let Some(org) = host.strip_suffix(".visualstudio.com") {
            parts.retain(|p| p != "DefaultCollection");
            (org.to_owned(), parts)
        } else {
            return Err(OTHER);
        }
    } else {
        let mut parts: Vec<String> = text.split('/').map(str::trim).filter(|p| !p.is_empty()).map(str::to_owned).collect();
        if parts.is_empty() {
            return Err("Enter the organization name or its URL.");
        }
        let org = parts.remove(0);
        (org, parts)
    };
    if org.chars().count() > NAME_LIMIT {
        return Err(LONG);
    }
    let edge = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    if !org.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || !edge(org.chars().next()) || !edge(org.chars().last()) {
        return Err(NAME);
    }
    rest.truncate(1);
    let project = rest.pop().filter(|p| !p.starts_with('_') && project_name(p));
    Ok(Address { org, project })
}

pub(crate) fn decode(part: &str) -> String {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%').then(|| part.get(at + 1..at + 3)).flatten().and_then(|hex| u8::from_str_radix(hex, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn token_page(org: &str) -> String {
    format!("https://dev.azure.com/{org}/_usersSettings/tokens")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    Reads,
    NoAccess,
    NotFound,
    Failed,
    #[default]
    Untested,
}

const REACHES: [(Reach, &str); 5] =
    [(Reach::Reads, "reads"), (Reach::NoAccess, "no access"), (Reach::NotFound, "not found"), (Reach::Failed, "failed"), (Reach::Untested, "not tested")];

impl Reach {
    pub fn name(self) -> &'static str {
        REACHES.iter().find(|r| r.0 == self).map_or("not tested", |r| r.1)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Finding {
    pub reach: Reach,
    pub note: String,
}

impl Finding {
    pub fn reads() -> Finding {
        Finding { reach: Reach::Reads, note: String::new() }
    }

    pub fn untested(note: &str) -> Finding {
        Finding { reach: Reach::Untested, note: note.to_owned() }
    }

    pub fn ok(&self) -> bool {
        self.reach == Reach::Reads
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Access {
    pub project: String,
    pub work: Finding,
    pub code: Finding,
    pub build: Finding,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Holder {
    pub org: String,
    pub account: String,
    pub display_name: String,
    pub expires: Option<String>,
    pub enabled: bool,
    pub checked: String,
    pub listing: Finding,
    pub access: Vec<Access>,
}

impl Holder {
    pub fn is(&self, org: &str, account: &str) -> bool {
        self.org.eq_ignore_ascii_case(org) && self.account.eq_ignore_ascii_case(account)
    }

    pub fn on(&self, project: &str) -> Option<&Access> {
        self.access.iter().find(|a| a.project.eq_ignore_ascii_case(project))
    }

    pub fn projects(&self) -> Vec<String> {
        self.access.iter().map(|a| a.project.clone()).collect()
    }

    fn take(&mut self, verdict: Verdict, now: &str) {
        self.display_name = verdict.display_name;
        self.listing = verdict.listing;
        self.checked = now.to_owned();
        for access in verdict.access.into_iter().filter(|a| !a.project.is_empty()) {
            match self.access.iter_mut().find(|a| a.project.eq_ignore_ascii_case(&access.project)) {
                Some(old) => *old = access,
                None => self.access.push(access),
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub org: String,
    pub project: String,
    pub work: Option<String>,
    pub code: Option<String>,
    pub confirmed: bool,
}

impl Place {
    pub fn is(&self, org: &str, project: &str) -> bool {
        self.org.eq_ignore_ascii_case(org) && self.project.eq_ignore_ascii_case(project)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Book {
    pub holders: Vec<Holder>,
    pub places: Vec<Place>,
    pub imported: bool,
}

impl Book {
    pub fn holder(&self, org: &str, account: &str) -> Option<&Holder> {
        self.holders.iter().find(|h| h.is(org, account))
    }

    fn holder_mut(&mut self, org: &str, account: &str) -> Option<&mut Holder> {
        self.holders.iter_mut().find(|h| h.is(org, account))
    }

    pub fn place(&self, org: &str, project: &str) -> Option<&Place> {
        self.places.iter().find(|p| p.is(org, project))
    }

    pub fn writer(&self, org: &str, project: &str, code: bool) -> Option<Acting> {
        acting(&self.places, org, project, code)
    }

    pub fn readers(&self, org: &str, project: &str, code: bool) -> Vec<String> {
        let reads = |a: &Access| if code { a.code.ok() } else { a.work.ok() };
        self.holders.iter().filter(|h| h.enabled && h.org.eq_ignore_ascii_case(org) && h.on(project).is_some_and(reads)).map(|h| h.account.clone()).collect()
    }

    pub fn suggest(&self, org: &str, project: &str) -> Place {
        let old = self.place(org, project);
        let pick = |code: bool| {
            let readers = self.readers(org, project, code);
            let now = old.and_then(|p| if code { p.code.clone() } else { p.work.clone() });
            now.filter(|n| readers.iter().any(|r| r.eq_ignore_ascii_case(n))).or_else(|| readers.first().cloned())
        };
        Place { org: org.to_owned(), project: project.to_owned(), work: pick(false), code: pick(true), confirmed: false }
    }

    pub fn route(&mut self, place: Place) {
        match self.places.iter_mut().find(|p| p.is(&place.org, &place.project)) {
            Some(old) => *old = place,
            None => self.places.push(place),
        }
    }

    pub fn put(&mut self, holder: Holder, places: Vec<Place>) {
        match self.holders.iter_mut().find(|h| h.is(&holder.org, &holder.account)) {
            Some(old) => *old = holder,
            None => self.holders.push(holder),
        }
        for place in places {
            self.route(place);
        }
        self.holders.sort_by_key(|h| (h.org.to_lowercase(), h.account.to_lowercase()));
        self.places.sort_by_key(|p| (p.org.to_lowercase(), p.project.to_lowercase()));
    }

    pub fn recheck(&mut self, org: &str, account: &str, verdict: Verdict, now: &str) {
        if let Some(holder) = self.holder_mut(org, account) {
            holder.take(verdict, now);
        }
    }

    pub fn enable(&mut self, org: &str, account: &str, on: bool) {
        if let Some(holder) = self.holder_mut(org, account) {
            holder.enabled = on;
        }
    }

    pub fn remove(&mut self, org: &str, account: &str) {
        self.holders.retain(|h| !h.is(org, account));
        self.settle(org);
    }

    pub fn drop_project(&mut self, org: &str, project: &str) {
        for holder in self.holders.iter_mut().filter(|h| h.org.eq_ignore_ascii_case(org)) {
            holder.access.retain(|a| !a.project.eq_ignore_ascii_case(project));
        }
        self.settle(org);
    }

    fn settle(&mut self, org: &str) {
        let holders = &self.holders;
        self.places.retain(|p| !p.org.eq_ignore_ascii_case(org) || holders.iter().any(|h| h.org.eq_ignore_ascii_case(org) && h.on(&p.project).is_some()));
        for at in 0..self.places.len() {
            let place = &self.places[at];
            if !place.org.eq_ignore_ascii_case(org) {
                continue;
            }
            let gone = |who: &Option<String>| who.as_ref().is_some_and(|who| self.holder(org, who).is_none());
            if gone(&place.work) || gone(&place.code) {
                self.places[at] = self.suggest(org, &place.project.clone());
            }
        }
    }
}

fn finding_json(finding: &Finding) -> Value {
    json!({"reach": finding.reach.name(), "note": finding.note})
}

fn finding_from(value: Option<&Value>) -> Finding {
    let field = |name: &str| value.and_then(|v| v.get(name)).and_then(Value::as_str).unwrap_or_default();
    let reach = REACHES.iter().find(|r| r.1 == field("reach")).map_or(Reach::Untested, |r| r.0);
    Finding { reach, note: field("note").to_owned() }
}

pub fn load_book(path: &Path) -> Result<Book, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == Io::NotFound => return Ok(Book::default()),
        Err(error) => return Err(format!("cannot read {}: {}", path.display(), error.kind())),
    };
    let root: Value = serde_json::from_str(&text).map_err(|_| format!("{} is not valid JSON", path.display()))?;
    fn rows<'v>(value: &'v Value, name: &str) -> &'v [Value] {
        value.get(name).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
    }
    let text = |value: &Value, name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
    if !root.get("accounts").is_some_and(Value::is_array) {
        return Err(format!("{} has no account list", path.display()));
    }
    let holders = rows(&root, "accounts").iter().filter_map(|row| {
        let access = rows(row, "access").iter().filter_map(|a| {
            Some(Access { project: text(a, "project")?, work: finding_from(a.get("work")), code: finding_from(a.get("code")), build: finding_from(a.get("build")) })
        });
        Some(Holder {
            org: text(row, "org")?,
            account: text(row, "account")?,
            display_name: text(row, "name").unwrap_or_default(),
            expires: text(row, "expires"),
            enabled: row.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            checked: text(row, "checked").unwrap_or_default(),
            listing: finding_from(row.get("listing")),
            access: access.collect(),
        })
    });
    let places = rows(&root, "projects").iter().filter_map(|row| {
        let confirmed = row.get("confirmed").and_then(Value::as_bool).unwrap_or_default();
        Some(Place { org: text(row, "org")?, project: text(row, "project")?, work: text(row, "work"), code: text(row, "code"), confirmed })
    });
    let imported = root.get("imported").and_then(Value::as_bool).unwrap_or_default();
    Ok(Book { holders: holders.collect(), places: places.collect(), imported })
}

pub fn save_book(path: &Path, book: &Book) -> Result<(), String> {
    let holders: Vec<Value> = book
        .holders
        .iter()
        .map(|h| {
            let access: Vec<Value> = h
                .access
                .iter()
                .map(|a| json!({"project": a.project, "work": finding_json(&a.work), "code": finding_json(&a.code), "build": finding_json(&a.build)}))
                .collect();
            json!({
                "org": h.org, "account": h.account, "name": h.display_name, "expires": h.expires, "enabled": h.enabled,
                "checked": h.checked, "listing": finding_json(&h.listing), "access": access
            })
        })
        .collect();
    let places: Vec<Value> =
        book.places.iter().map(|p| json!({"org": p.org, "project": p.project, "work": p.work, "code": p.code, "confirmed": p.confirmed})).collect();
    write_whole(path, &json!({"accounts": holders, "projects": places, "imported": book.imported}))
}

pub trait Vault: Send + Sync {
    fn read(&self, name: &str) -> Result<Option<Secret>, String>;
    fn write(&self, name: &str, secret: &Secret) -> Result<(), String>;
    fn delete(&self, name: &str) -> Result<(), String>;
}

pub fn vault_name(org: &str, account: &str) -> String {
    format!("{}/{}", org.to_lowercase(), account.to_lowercase())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    pub cause: String,
    pub fix: String,
}

impl Trouble {
    pub fn new(cause: impl Into<String>, fix: impl Into<String>) -> Trouble {
        Trouble { cause: cause.into(), fix: fix.into() }
    }
}

#[derive(Debug)]
pub enum Order {
    Load,
    Verify { org: String, projects: Vec<String>, token: Option<Secret>, expect: Option<String> },
    Save { holder: Holder, places: Vec<Place>, token: Option<Secret> },
    Check { org: String, account: String },
    Enable { org: String, account: String, on: bool },
    Route(Place),
    Remove { org: String, account: String },
    DropProject { org: String, project: String },
    Import,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    Verdict(Verdict),
    Book { book: Book, notes: Vec<String>, can_import: bool },
}

pub fn same_account(verdict: &Verdict, expect: Option<&str>) -> Result<(), Trouble> {
    match expect {
        Some(expect) if !expect.eq_ignore_ascii_case(&verdict.account) => Err(Trouble::new(
            format!("This PAT belongs to {}, not to {expect}. Nothing was saved.", verdict.account),
            format!("Sign in to Azure DevOps as {expect}, create a PAT there and paste it. To use {}, add it as a new account.", verdict.account),
        )),
        _ => Ok(()),
    }
}

fn outcome(result: &Result<Receipt, WriteError>) -> Value {
    fn rows<T>(rows: &[Row<T>], id: impl Fn(&T) -> u32) -> Value {
        let name = |row: &Row<T>| match row {
            Row::Done(value) => format!("done {}", id(value)),
            Row::Failed(_) => "failed".into(),
            Row::Unsure(_) => "unsure".into(),
            Row::NotSent => "not sent".into(),
        };
        json!(rows.iter().map(name).collect::<Vec<_>>())
    }
    match result {
        Ok(Receipt::Items(items)) => rows(items, |i| i.id),
        Ok(Receipt::Links(links)) => rows(links, |id| *id),
        Ok(Receipt::Review(report)) => json!({"comments": rows(&report.notes, |id| *id), "vote": report.vote.as_ref().map(|v| v.done().is_some())}),
        Ok(Receipt::Item { item, .. }) => json!(format!("done, revision {}", item.rev)),
        Ok(Receipt::Pr(pr)) => json!(format!("done {}", pr.id)),
        Ok(_) => json!("done"),
        Err(WriteError::Ado(error)) => json!({"failed": format!("{:?}", error.kind), "status": error.status, "unsure": error.unsure}),
        Err(error) => json!({"failed": error.to_string(), "unsure": error.unsure()}),
    }
}

pub fn audit_write(path: &Path, write: &Write, result: &Result<Receipt, WriteError>, at: &str) {
    let (target, what) = write.about();
    let mut places: Vec<Value> = Vec::new();
    for place in write.places() {
        let row = json!({"org": place.org, "project": place.project, "account": place.account});
        if !places.contains(&row) {
            places.push(row);
        }
    }
    let line = json!({"at": at, "places": places, "target": target, "what": what, "result": outcome(result)});
    let _ = add_line(path, &line);
}

pub struct Desk {
    transport: Arc<dyn Transport + Send>,
    vault: Arc<dyn Vault>,
    file: PathBuf,
    old_file: Option<PathBuf>,
    now: fn() -> String,
    open: Mutex<Option<(Option<SystemTime>, Import)>>,
    turn: Mutex<()>,
}

impl Desk {
    pub fn new(transport: Arc<dyn Transport + Send>, vault: Arc<dyn Vault>, folder: &Path, old_file: Option<PathBuf>, now: fn() -> String) -> Desk {
        Desk { transport, vault, file: folder.join("accounts.json"), old_file, now, open: Mutex::new(None), turn: Mutex::new(()) }
    }

    pub fn transport(&self) -> &dyn Transport {
        &*self.transport
    }

    pub fn connections(&self) -> Result<Import, String> {
        let stamp = fs::metadata(&self.file).and_then(|m| m.modified()).ok();
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached, found)) = &*open
            && *cached == stamp
        {
            return Ok(found.clone());
        }
        let found = self.connect(&load_book(&self.file)?);
        if found.problems.is_empty() {
            *open = Some((stamp, found.clone()));
        }
        Ok(found)
    }

    pub fn writer(&self, org: &str, project: &str, code: bool) -> Option<Acting> {
        self.connections().ok()?.writer(org, project, code)
    }

    pub fn read(&self, read: &Read) -> Result<Data, String> {
        read_with(self.transport(), self.connections()?, read)
    }

    pub fn write(&self, write: &Write, reviewed: SystemTime) -> Result<Receipt, WriteError> {
        let found = self.connections().map_err(WriteError::Setup)?;
        // The checks before a write must see the server as it is now.
        self.transport.forget();
        let result = write_with(self.transport(), &found, write, reviewed);
        audit_write(&self.audit_file(), write, &result, &(self.now)());
        result
    }

    pub fn audit_file(&self) -> PathBuf {
        self.file.with_file_name("audit.jsonl")
    }

    fn connect(&self, book: &Book) -> Import {
        let mut found = Import { routes: book.places.clone(), ..Import::default() };
        for holder in book.holders.iter().filter(|h| h.enabled) {
            let token = match self.vault.read(&vault_name(&holder.org, &holder.account)) {
                Ok(Some(token)) => token,
                Ok(None) => {
                    found.problems.push(format!("{} on {}: the {STORE} has no PAT. Open Accounts and replace the PAT.", holder.account, holder.org));
                    continue;
                }
                Err(error) => {
                    found.problems.push(format!("{} on {}: cannot read the {STORE}: {error}", holder.account, holder.org));
                    continue;
                }
            };
            found.connections.extend(holder.access.iter().map(|a| Connection {
                key: holder.org.clone(),
                org: holder.org.clone(),
                project: a.project.clone(),
                token: token.clone(),
                account: Some(holder.account.clone()),
            }));
        }
        found.connections.sort_by_key(|c| {
            let work = book.place(&c.org, &c.project).and_then(|p| p.work.as_deref());
            work.is_none_or(|w| c.account.as_deref().is_none_or(|a| !a.eq_ignore_ascii_case(w)))
        });
        found
    }

    pub fn run(&self, order: Order) -> Result<Done, Trouble> {
        let _turn = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        // Anything but a look at the list may change who is signed in, or asks to check it again.
        // Forget before, so the order reads fresh, and after, so nothing read meanwhile stays.
        struct Forget<'a>(&'a dyn Transport);
        impl Drop for Forget<'_> {
            fn drop(&mut self) {
                self.0.forget();
            }
        }
        let _forget = (!matches!(order, Order::Load)).then(|| {
            self.transport.forget();
            Forget(self.transport())
        });
        if let Order::Verify { org, projects, token, expect } = order {
            let token = match (token, &expect) {
                (Some(token), _) => token,
                (None, Some(account)) => self.stored(&org, account)?,
                (None, None) => return Err(Trouble::new("There is no PAT.", "Paste the PAT.")),
            };
            let verdict = verify_with(self.transport(), &org, &token, &projects)?;
            same_account(&verdict, expect.as_deref())?;
            return Ok(Done::Verdict(verdict));
        }
        let _guard = self.lock_file().map_err(|e| Trouble::new(format!("cannot lock {}: {e}", self.file.display()), "Check that the folder is writable, then try again."))?;
        let mut book = load_book(&self.file).map_err(|e| Trouble::new(e, format!("Correct or move the file, then try again. The PATs in the {STORE} are safe.")))?;
        match order {
            Order::Load => return Ok(self.done(book, Vec::new())),
            Order::Verify { .. } => {}
            Order::Save { holder, places, token } => {
                let name = vault_name(&holder.org, &holder.account);
                let old = if token.is_some() { self.vault.read(&name).ok().flatten() } else { None };
                if let Some(token) = &token {
                    self.keep(&name, token)?;
                }
                book.put(holder, places);
                if let Err(trouble) = self.save(&book) {
                    if token.is_some() {
                        let _ = match &old {
                            Some(old) => self.vault.write(&name, old),
                            None => self.vault.delete(&name),
                        };
                    }
                    return Err(trouble);
                }
                let notes = token.as_ref().and_then(|token| self.shared(&book, &name, token)).into_iter().collect();
                return Ok(self.done(book, notes));
            }
            Order::Check { org, account } => {
                let token = self.stored(&org, &account)?;
                let projects = book.holder(&org, &account).map(Holder::projects).unwrap_or_default();
                let verdict = verify_with(self.transport(), &org, &token, &projects)?;
                same_account(&verdict, Some(&account))?;
                book.recheck(&org, &account, verdict, &(self.now)());
            }
            Order::Enable { org, account, on } => book.enable(&org, &account, on),
            Order::Route(place) => book.route(place),
            Order::Remove { org, account } => {
                self.vault.delete(&vault_name(&org, &account)).map_err(|e| {
                    Trouble::new(format!("The {STORE} did not remove the PAT: {e}"), format!("Unlock the {STORE} and try again. The account is still here."))
                })?;
                book.remove(&org, &account);
            }
            Order::DropProject { org, project } => book.drop_project(&org, &project),
            Order::Import => {
                let mut kept = Vec::new();
                let result = self.import_old(&mut book, &mut kept).and_then(|notes| self.save(&book).map(|()| notes));
                return match result {
                    Ok(notes) => Ok(self.done(book, notes)),
                    Err(trouble) => {
                        for name in &kept {
                            let _ = self.vault.delete(name);
                        }
                        Err(trouble)
                    }
                };
            }
        }
        self.save(&book)?;
        Ok(self.done(book, Vec::new()))
    }

    fn done(&self, book: Book, notes: Vec<String>) -> Done {
        let can_import = !book.imported && self.old_file.as_ref().is_some_and(|p| p.is_file());
        Done::Book { book, notes, can_import }
    }

    fn lock_file(&self) -> std::io::Result<fs::File> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        let file = fs::OpenOptions::new().create(true).read(true).write(true).open(self.file.with_file_name("accounts.lock"))?;
        file.lock()?;
        Ok(file)
    }

    fn save(&self, book: &Book) -> Result<(), Trouble> {
        *self.open.lock().unwrap_or_else(|e| e.into_inner()) = None;
        save_book(&self.file, book).map_err(|e| Trouble::new(e, "Check that the folder is writable, then try again."))
    }

    fn shared(&self, book: &Book, name: &str, token: &Secret) -> Option<String> {
        let org = name.split('/').next()?;
        let same = |h: &&Holder| !h.org.eq_ignore_ascii_case(org) && self.vault.read(&vault_name(&h.org, &h.account)).ok().flatten().is_some_and(|other| other.expose() == token.expose());
        let others: Vec<&str> = book.holders.iter().filter(same).map(|h| h.org.as_str()).collect();
        (!others.is_empty()).then(|| format!("The same PAT is used for {org} and {}, so it is a PAT for all organizations. Create one PAT for each organization and replace it here.", others.join(", ")))
    }

    fn keep(&self, name: &str, token: &Secret) -> Result<(), Trouble> {
        self.vault.write(name, token).map_err(|e| Trouble::new(format!("The {STORE} did not save the PAT: {e}"), format!("Unlock the {STORE} and try again.")))
    }

    fn stored(&self, org: &str, account: &str) -> Result<Secret, Trouble> {
        match self.vault.read(&vault_name(org, account)) {
            Ok(Some(token)) => Ok(token),
            Ok(None) => Err(Trouble::new(format!("The {STORE} has no PAT for {account} on {org}."), "Replace the PAT.")),
            Err(e) => Err(Trouble::new(format!("The {STORE} did not give the PAT: {e}"), format!("Unlock the {STORE} and try again."))),
        }
    }

    fn import_old(&self, book: &mut Book, taken: &mut Vec<String>) -> Result<Vec<String>, Trouble> {
        let missing = || Trouble::new("There is no old PAT file to import.", "Add the account by hand.");
        let file = self.old_file.as_ref().ok_or_else(missing)?;
        let old = import(file).map_err(|e| Trouble::new(e, "Add the account by hand."))?;
        let mut notes = old.problems;
        let mut tokens: Vec<(&Connection, Vec<String>)> = Vec::new();
        for connection in &old.connections {
            match tokens.iter_mut().find(|(c, _)| c.org.eq_ignore_ascii_case(&connection.org) && c.token == connection.token) {
                Some((_, projects)) => projects.push(connection.project.clone()),
                None => tokens.push((connection, vec![connection.project.clone()])),
            }
        }
        let mut found: Vec<(&Connection, Vec<String>, Verdict)> = Vec::new();
        for (connection, projects) in tokens {
            match verify_with(self.transport(), &connection.org, &connection.token, &projects) {
                Ok(verdict) => found.push((connection, projects, verdict)),
                Err(trouble) => notes.push(format!("PAT `{}` for {} was not imported. {}", connection.key, connection.org, trouble.cause)),
            }
        }
        found.sort_by_key(|(_, _, verdict)| std::cmp::Reverse(verdict.score()));
        let known: BTreeSet<String> = book.holders.iter().map(|h| vault_name(&h.org, &h.account)).collect();
        for at in 0..found.len() {
            let (connection, _, verdict) = &found[at];
            let name = vault_name(&connection.org, &verdict.account);
            if known.contains(&name) {
                notes.push(format!("PAT `{}` was not imported: {} on {} already has a PAT.", connection.key, verdict.account, connection.org));
                continue;
            }
            if taken.contains(&name) {
                notes.push(format!("PAT `{}` was not imported: an account has one PAT for each organization, and another PAT of {} on {} reads the same or more.", connection.key, verdict.account, connection.org));
                continue;
            }
            let same = |other: &&(&Connection, Vec<String>, Verdict)| vault_name(&other.0.org, &other.2.account) == name;
            let mut union: BTreeSet<String> = found.iter().filter(same).flat_map(|f| f.1.iter().cloned()).collect();
            let ids: BTreeSet<&str> = found.iter().filter(|f| f.0.org.eq_ignore_ascii_case(&connection.org)).map(|f| f.2.id.as_str()).collect();
            let ids: Vec<&str> = ids.into_iter().collect();
            let others: Vec<String> = verdict.projects.iter().filter(|p| !union.iter().any(|u| u.eq_ignore_ascii_case(p))).cloned().collect();
            let busy = projects_with_pull_requests(self.transport(), &connection.org, &connection.token, &others, &ids);
            if !busy.is_empty() {
                notes.push(format!("Added {} on {} too, because it has open pull requests of your accounts.", busy.join(", "), connection.org));
            }
            union.extend(busy);
            let union: Vec<String> = union.into_iter().collect();
            let verdict = if union.len() > found[at].1.len() {
                verify_with(self.transport(), &connection.org, &connection.token, &union).unwrap_or_else(|_| verdict.clone())
            } else {
                verdict.clone()
            };
            taken.push(name.clone());
            self.keep(&name, &connection.token)?;
            let mut holder = Holder { org: connection.org.clone(), account: verdict.account.clone(), enabled: true, ..Holder::default() };
            holder.take(verdict, &(self.now)());
            book.put(holder, Vec::new());
            for project in union {
                let place = book.suggest(&connection.org, &project);
                book.route(place);
            }
        }
        if taken.is_empty() {
            let cause = if notes.is_empty() { "The old file has no PAT.".to_owned() } else { notes.join(" ") };
            return Err(Trouble::new(cause, "Add the account by hand."));
        }
        book.imported = true;
        Ok(notes)
    }
}

impl Book {
    pub fn holder_after(&self, verdict: &Verdict, expires: Option<String>, now: &str) -> Holder {
        let fresh = || Holder { org: verdict.org.clone(), account: verdict.account.clone(), enabled: true, ..Holder::default() };
        let mut holder = self.holder(&verdict.org, &verdict.account).cloned().unwrap_or_else(fresh);
        holder.expires = expires;
        holder.enabled = true;
        holder.take(verdict.clone(), now);
        holder
    }
}
