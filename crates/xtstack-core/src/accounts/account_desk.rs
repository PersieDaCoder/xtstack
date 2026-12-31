use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use serde_json::{Value, json};

use crate::accounts::account_book::{Book, Holder, Place, load_book, same_account, save_book};
use crate::accounts::check_access::{Verdict, projects_with_pull_requests, verify_with};
use crate::accounts::credentials::{Acting, Connection, Import, STORE, Secret, import};
use crate::ado_http::client::Transport;
use crate::connectors::connector::Asked;
use crate::connectors::dispatch;
use crate::connectors::provider::{Provider, org_name, token_scope};
use crate::data::read_dispatch::{Data, Read};
use crate::data::write_dispatch::{Receipt, Row, Write};
use crate::data::write_errors::WriteError;
use crate::storage::write_log::add_line;

pub trait Vault: Send + Sync {
    fn read(&self, name: &str) -> Result<Option<Secret>, String>;
    fn write(&self, name: &str, secret: &Secret) -> Result<(), String>;
    fn delete(&self, name: &str) -> Result<(), String>;
}

/// The name of a token in the credential store. One GitHub token serves all repositories of its account.
pub fn vault_name(org: &str, account: &str) -> String {
    format!("{}/{}", token_scope(org), account.to_lowercase())
}

/// `PAT` or `token`. It takes an `org` or the name of a token in the credential store.
fn word(org: &str) -> &'static str {
    Provider::of(org).token_name()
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
        Ok(Receipt::Review(report)) => {
            json!({"comments": rows(&report.notes, |id| *id), "vote": report.vote.as_ref().map(|v| v.done().is_some())})
        }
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
    pub(crate) now: fn() -> String,
    open: Mutex<Option<(Option<SystemTime>, Import)>>,
    turn: Mutex<()>,
}

impl Desk {
    pub fn new(
        transport: Arc<dyn Transport + Send>,
        vault: Arc<dyn Vault>,
        folder: &Path,
        old_file: Option<PathBuf>,
        now: fn() -> String,
    ) -> Desk {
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
        dispatch::read(self.transport(), self.connections()?, read)
    }

    pub fn write(&self, write: &Write, reviewed: SystemTime) -> Result<Receipt, WriteError> {
        let found = self.connections().map_err(WriteError::Setup)?;
        // The checks before a write must see the server as it is now.
        self.transport.forget();
        let result = dispatch::write(self.transport(), &found, write, reviewed);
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
                    let (account, org, token) = (&holder.account, org_name(&holder.org), word(&holder.org));
                    found.problems.push(format!("{account} on {org}: the {STORE} has no {token}. Open Accounts and replace the {token}."));
                    continue;
                }
                Err(error) => {
                    found.problems.push(format!("{} on {}: cannot read the {STORE}: {error}", holder.account, org_name(&holder.org)));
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
                (None, None) => {
                    return Err(Trouble::new(format!("There is no {}.", word(&org)), format!("Paste the {}.", word(&org))));
                }
            };
            let asked = Asked { org: &org, token: &token, account: expect.as_deref(), projects: &projects };
            let verdict = dispatch::verify(self.transport(), &asked)?;
            same_account(&verdict, expect.as_deref())?;
            return Ok(Done::Verdict(verdict));
        }
        let _guard = self.lock_file().map_err(|e| {
            Trouble::new(format!("cannot lock {}: {e}", self.file.display()), "Check that the folder is writable, then try again.")
        })?;
        let mut book = load_book(&self.file)
            .map_err(|e| Trouble::new(e, format!("Correct or move the file, then try again. The tokens in the {STORE} are safe.")))?;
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
                let asked = Asked { org: &org, token: &token, account: Some(&account), projects: &projects };
                let verdict = dispatch::verify(self.transport(), &asked)?;
                same_account(&verdict, Some(&account))?;
                book.recheck(&org, &account, verdict, &(self.now)());
            }
            Order::Enable { org, account, on } => book.enable(&org, &account, on),
            Order::Route(place) => book.route(place),
            Order::Remove { org, account } => {
                book.remove(&org, &account);
                self.drop_unused(&book, [vault_name(&org, &account)])?;
            }
            Order::DropProject { org, project } => {
                let before: BTreeSet<String> = book.holders.iter().map(|h| vault_name(&h.org, &h.account)).collect();
                book.drop_project(&org, &project);
                self.drop_unused(&book, before)?;
            }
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
        let file =
            fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(self.file.with_file_name("accounts.lock"))?;
        file.lock()?;
        Ok(file)
    }

    fn save(&self, book: &Book) -> Result<(), Trouble> {
        *self.open.lock().unwrap_or_else(|e| e.into_inner()) = None;
        save_book(&self.file, book).map_err(|e| Trouble::new(e, "Check that the folder is writable, then try again."))
    }

    fn shared(&self, book: &Book, name: &str, token: &Secret) -> Option<String> {
        let org = name.split('/').next().filter(|org| Provider::of(org) == Provider::AzureDevOps)?;
        let same = |h: &&Holder| {
            Provider::of(&h.org) == Provider::AzureDevOps
                && !h.org.eq_ignore_ascii_case(org)
                && self.vault.read(&vault_name(&h.org, &h.account)).ok().flatten().is_some_and(|other| other.expose() == token.expose())
        };
        let others: Vec<&str> = book.holders.iter().filter(same).map(|h| h.org.as_str()).collect();
        (!others.is_empty()).then(|| format!("The same PAT is used for {org} and {}, so it is a PAT for all organizations. Create one PAT for each organization and replace it here.", others.join(", ")))
    }

    /// Deletes these tokens, but not one that an account in the book still uses.
    fn drop_unused(&self, book: &Book, names: impl IntoIterator<Item = String>) -> Result<(), Trouble> {
        let used: BTreeSet<String> = book.holders.iter().map(|h| vault_name(&h.org, &h.account)).collect();
        for name in names.into_iter().filter(|name| !used.contains(name)) {
            self.vault.delete(&name).map_err(|e| {
                Trouble::new(
                    format!("The {STORE} did not remove the {}: {e}", word(&name)),
                    format!("Unlock the {STORE} and try again. The account is still here."),
                )
            })?;
        }
        Ok(())
    }

    fn keep(&self, name: &str, token: &Secret) -> Result<(), Trouble> {
        self.vault.write(name, token).map_err(|e| {
            Trouble::new(format!("The {STORE} did not save the {}: {e}", word(name)), format!("Unlock the {STORE} and try again."))
        })
    }

    fn stored(&self, org: &str, account: &str) -> Result<Secret, Trouble> {
        match self.vault.read(&vault_name(org, account)) {
            Ok(Some(token)) => Ok(token),
            Ok(None) => Err(Trouble::new(
                format!("The {STORE} has no {} for {account} on {}.", word(org), org_name(org)),
                format!("Replace the {}.", word(org)),
            )),
            Err(e) => {
                Err(Trouble::new(format!("The {STORE} did not give the {}: {e}", word(org)), format!("Unlock the {STORE} and try again.")))
            }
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
                notes.push(format!(
                    "PAT `{}` was not imported: {} on {} already has a PAT.",
                    connection.key, verdict.account, connection.org
                ));
                continue;
            }
            if taken.contains(&name) {
                notes.push(format!("PAT `{}` was not imported: an account has one PAT for each organization, and another PAT of {} on {} reads the same or more.", connection.key, verdict.account, connection.org));
                continue;
            }
            let same = |other: &&(&Connection, Vec<String>, Verdict)| vault_name(&other.0.org, &other.2.account) == name;
            let mut union: BTreeSet<String> = found.iter().filter(same).flat_map(|f| f.1.iter().cloned()).collect();
            let ids: BTreeSet<&str> =
                found.iter().filter(|f| f.0.org.eq_ignore_ascii_case(&connection.org)).map(|f| f.2.id.as_str()).collect();
            let ids: Vec<&str> = ids.into_iter().collect();
            let others: Vec<String> =
                verdict.projects.iter().filter(|p| !union.iter().any(|u| u.eq_ignore_ascii_case(p))).cloned().collect();
            let busy = projects_with_pull_requests(self.transport(), &connection.org, &connection.token, &others, &ids);
            if !busy.is_empty() {
                notes.push(format!(
                    "Added {} on {} too, because it has open pull requests of your accounts.",
                    busy.join(", "),
                    connection.org
                ));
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
