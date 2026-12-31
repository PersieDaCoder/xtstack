use std::fs;
use std::io::ErrorKind as Io;
use std::path::Path;

use serde_json::{Value, json};
use url::Url;

use crate::accounts::account_desk::{Trouble, vault_name};
use crate::accounts::check_access::Verdict;
use crate::accounts::credentials::{Acting, acting, project_name};
use crate::connectors::provider::{Provider, token_scope};
use crate::storage::store::write_whole;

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

pub use crate::connectors::provider::token_page;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    Reads,
    NoAccess,
    NotFound,
    Failed,
    #[default]
    Untested,
}

const REACHES: [(Reach, &str); 5] = [
    (Reach::Reads, "reads"),
    (Reach::NoAccess, "no access"),
    (Reach::NotFound, "not found"),
    (Reach::Failed, "failed"),
    (Reach::Untested, "not tested"),
];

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

    pub(crate) fn take(&mut self, verdict: Verdict, now: &str) {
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
        self.holders
            .iter()
            .filter(|h| h.enabled && h.org.eq_ignore_ascii_case(org) && h.on(project).is_some_and(reads))
            .map(|h| h.account.clone())
            .collect()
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
        // The date belongs to the token, so each place that uses the token gets it.
        let token = vault_name(&holder.org, &holder.account);
        for other in self.holders.iter_mut().filter(|h| vault_name(&h.org, &h.account) == token) {
            other.expires.clone_from(&holder.expires);
        }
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
        // Elsewhere one `org` is one project, so nothing is left of the account there.
        if Provider::of(org) != Provider::AzureDevOps {
            self.holders.retain(|h| !h.org.eq_ignore_ascii_case(org) || !h.access.is_empty());
        }
        self.settle(org);
    }

    fn settle(&mut self, org: &str) {
        let holders = &self.holders;
        self.places.retain(|p| {
            !p.org.eq_ignore_ascii_case(org) || holders.iter().any(|h| h.org.eq_ignore_ascii_case(org) && h.on(&p.project).is_some())
        });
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
            Some(Access {
                project: text(a, "project")?,
                work: finding_from(a.get("work")),
                code: finding_from(a.get("code")),
                build: finding_from(a.get("build")),
            })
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
    let places: Vec<Value> = book
        .places
        .iter()
        .map(|p| json!({"org": p.org, "project": p.project, "work": p.work, "code": p.code, "confirmed": p.confirmed}))
        .collect();
    write_whole(path, &json!({"accounts": holders, "projects": places, "imported": book.imported}))
}

pub fn same_account(verdict: &Verdict, expect: Option<&str>) -> Result<(), Trouble> {
    let service = Provider::of(&verdict.org);
    let token = service.token_name();
    match expect {
        Some(expect) if !expect.eq_ignore_ascii_case(&verdict.account) => Err(Trouble::new(
            format!("This {token} belongs to {}, not to {expect}. Nothing was saved.", verdict.account),
            format!(
                "Sign in to {} as {expect}, create a {token} there and paste it. To use {}, add it as a new account.",
                service.name(),
                verdict.account
            ),
        )),
        _ => Ok(()),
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

    fn on_token<'a>(&'a self, org: &str, account: &str) -> impl Iterator<Item = &'a Holder> {
        let name = vault_name(org, account);
        self.holders.iter().filter(move |h| vault_name(&h.org, &h.account) == name)
    }

    /// The other places that use the same token. In Azure DevOps there are none.
    pub fn sharers(&self, org: &str, account: &str) -> Vec<&Holder> {
        self.on_token(org, account).filter(|h| !h.is(org, account)).collect()
    }

    /// The expiry date of a saved token, also when only another repository has it so far.
    pub fn token_expiry(&self, org: &str, account: &str) -> Option<String> {
        self.on_token(org, account).find_map(|h| h.expires.clone())
    }

    /// The accounts whose saved token can read `org`, each one once.
    pub fn accounts_for(&self, org: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for holder in self.holders.iter().filter(|h| h.enabled) {
            let known = out.iter().any(|a| a.eq_ignore_ascii_case(&holder.account));
            if !known && token_scope(&holder.org) == token_scope(org) {
                out.push(holder.account.clone());
            }
        }
        out
    }
}
