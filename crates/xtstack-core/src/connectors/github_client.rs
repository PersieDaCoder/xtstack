//! One signed-in account on one repository of GitHub, and the parts that all GitHub modules share.
//!
//! Most lists come from the REST API. What needs many requests there, such as the review threads of all
//! pull requests, comes from GraphQL. Both are on `api.github.com`.

use std::thread::ScopedJoinHandle;
use std::time::Duration;

use serde_json::{Value, json};

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, ErrorKind, Method, Transport, segment};
use crate::ado_http::read_helpers::{list, par_map, text};
use crate::connectors::provider::{bare, place_name};
use crate::connectors::rest_client::{RestClient, Sign};
use crate::data::live_pulse::reader;
use crate::data::write_dispatch::no_account;
use crate::data::write_errors::{PlanError, WriteError};
use crate::dates::{iso, millis};
use crate::model::{Person, Project};

const ROOT: &str = "https://api.github.com";
const WHO_KEPT: Duration = Duration::from_secs(10 * 60);

#[derive(Clone)]
struct Who {
    login: String,
    name: String,
}

pub(crate) struct Hub<'a> {
    pub(crate) client: RestClient<'a>,
    pub(crate) connection: &'a Connection,
    pub(crate) login: String,
    /// The full name of the account, or the login.
    pub(crate) name: String,
}

pub(crate) fn client<'a>(web: &'a dyn Transport, connection: &'a Connection) -> RestClient<'a> {
    RestClient::new(web, connection, ROOT.to_owned(), Sign::Bearer)
        .with_header("Accept", "application/vnd.github+json")
        .with_header("X-GitHub-Api-Version", "2022-11-28")
}

pub(crate) fn sign_in<'a>(client: RestClient<'a>, connection: &'a Connection) -> Result<Hub<'a>, AdoError> {
    let who = client.remembered("github user", "", WHO_KEPT, || {
        let user = client.get("/user", "sign in")?;
        let login = text(&user, "/login");
        if login.is_empty() {
            return Err(client.error(ErrorKind::Unauthorized, "sign in", "GitHub did not say who the token belongs to"));
        }
        let name = Some(text(&user, "/name")).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| login.clone());
        Ok(Who { login, name })
    })?;
    Ok(Hub { client, connection, login: who.login, name: who.name })
}

/// The connections that can sign in, and why the others cannot.
pub(crate) fn sign_in_all<'a>(web: &'a dyn Transport, all: &[&'a Connection]) -> (Vec<Hub<'a>>, Vec<(&'a Connection, AdoError)>) {
    let (mut hubs, mut failed) = (Vec::new(), Vec::new());
    for (connection, result) in all.iter().zip(par_map(all, |connection| sign_in(client(web, connection), connection))) {
        match result {
            Ok(hub) => hubs.push(hub),
            Err(error) => failed.push((*connection, error)),
        }
    }
    (hubs, failed)
}

/// Who can read this place, the account of the place first.
pub(crate) fn readers<'a>(web: &'a dyn Transport, found: &'a Import, place: &Project) -> Result<Vec<Hub<'a>>, String> {
    let mut wanted: Vec<&Connection> = Vec::new();
    for connection in found.connections.iter().filter(|c| c.org.eq_ignore_ascii_case(&place.org)) {
        if !wanted.iter().any(|c| c.token == connection.token) {
            wanted.push(connection);
        }
    }
    let (mut hubs, failed) = sign_in_all(web, &wanted);
    if hubs.is_empty() {
        let why: Vec<String> = failed.iter().map(|(_, error)| error.to_string()).collect();
        let none = || format!("There is no token for {}. Add it in Accounts.", place_name(&place.org, &place.project));
        return Err(if why.is_empty() { none() } else { why.join("; ") });
    }
    hubs.sort_by_key(|hub| !hub.login.eq_ignore_ascii_case(&place.account));
    Ok(hubs)
}

/// The first reader that gets an answer.
pub(crate) fn first<'h, 'a, T>(hubs: &'h [Hub<'a>], read: impl Fn(&Hub<'a>) -> Result<T, AdoError>) -> Result<(T, &'h Hub<'a>), String> {
    let mut why: Vec<String> = Vec::new();
    for hub in hubs {
        match read(hub) {
            Ok(value) => return Ok((value, hub)),
            Err(error) => why.push(error.to_string()),
        }
    }
    why.dedup();
    Err(why.join("; "))
}

/// The account that may write here. It must be the one that the user saw.
pub(crate) fn pen<'a>(web: &'a dyn Transport, found: &'a Import, place: &Project, code: bool) -> Result<Hub<'a>, WriteError> {
    if let Some(acting) = found.writer(&place.org, &place.project, code).filter(|a| !a.account.eq_ignore_ascii_case(&place.account)) {
        return Err(PlanError::WrongAccount { project: place.project.clone(), account: acting.account }.into());
    }
    let mut failed = None;
    for connection in found.connections.iter().filter(|c| c.org.eq_ignore_ascii_case(&place.org)) {
        if connection.account.as_ref().is_some_and(|a| !a.eq_ignore_ascii_case(&place.account)) {
            continue;
        }
        match sign_in(client(web, connection), connection) {
            Ok(hub) if hub.login.eq_ignore_ascii_case(&place.account) => return Ok(hub),
            Ok(_) => {}
            Err(error) => failed = Some(error),
        }
    }
    Err(failed.unwrap_or_else(|| no_account(place)).into())
}

impl Hub<'_> {
    /// A path below the repository. `rest` starts with a slash, or is empty.
    pub(crate) fn at(&self, rest: &str) -> String {
        let (owner, name) = self.names();
        format!("/repos/{}/{}{rest}", segment(owner), segment(name))
    }

    pub(crate) fn names(&self) -> (&str, &str) {
        bare(&self.connection.org).split_once('/').unwrap_or((bare(&self.connection.org), ""))
    }

    pub(crate) fn place(&self) -> Project {
        Project { org: self.connection.org.clone(), project: self.connection.project.clone(), account: self.login.clone() }
    }

    pub(crate) fn reader(&self) -> String {
        reader(&self.connection.org, &self.connection.key)
    }

    pub(crate) fn is_me(&self, login: &str) -> bool {
        login.eq_ignore_ascii_case(&self.login)
    }

    /// Items and comments with the HTML that GitHub makes of the Markdown.
    pub(crate) fn full(&self) -> RestClient<'_> {
        self.client.clone().with_header("Accept", "application/vnd.github.full+json")
    }

    /// Asks GraphQL about this repository. `query` gets `$owner` and `$name`. A part that the token may not
    /// read is null in the answer, and the reason is in the list.
    pub(crate) fn graph(&self, query: &str, mut variables: Value, operation: &'static str) -> Result<(Value, Vec<String>), AdoError> {
        let (owner, name) = self.names();
        variables["owner"] = json!(owner);
        variables["name"] = json!(name);
        let mut reply = self.client.ask("/graphql", &json!({"query": query, "variables": variables}), operation)?;
        let (kind, said) = problems(&reply);
        let data = reply.get_mut("data").map(Value::take).unwrap_or_default();
        if kind == ErrorKind::Throttled || !data.get("repository").is_some_and(Value::is_object) {
            let hint = if said.is_empty() { "the reply has no repository".to_owned() } else { format!("GitHub says: {}", said.join(". ")) };
            return Err(self.client.error(kind, operation, hint));
        }
        Ok((data, said))
    }

    /// Changes something with GraphQL. It is sent once.
    pub(crate) fn change(&self, mutation: &str, input: Value, operation: &'static str) -> Result<Value, AdoError> {
        let body = json!({"query": mutation, "variables": {"input": input}});
        let mut reply = self.client.write(Method::Post, "/graphql", Some(&body), operation)?;
        let (kind, said) = problems(&reply);
        if !said.is_empty() {
            return Err(self.client.error(kind, operation, format!("GitHub says: {}. Nothing was written", said.join(". "))));
        }
        Ok(reply.get_mut("data").map(Value::take).unwrap_or_default())
    }

    /// The first part of a change is saved, and the second is not.
    pub(crate) fn half(&self, error: AdoError, saved: &str) -> WriteError {
        let hint = error.hint.replace(". Nothing was written", "");
        AdoError { hint: format!("{saved} The next step failed: {hint}. Read it again before you go on"), unsure: true, ..error }.into()
    }
}

/// GraphQL answers with 200 also when it refuses. This reads its reasons.
fn problems(reply: &Value) -> (ErrorKind, Vec<String>) {
    let errors = list(reply, "errors");
    let kind = |wanted: &[&str]| errors.iter().any(|e| wanted.contains(&text(e, "/type").as_str()));
    let kind = if kind(&["RATE_LIMITED", "RATE_LIMIT"]) {
        ErrorKind::Throttled
    } else if kind(&["FORBIDDEN", "INSUFFICIENT_SCOPES"]) {
        ErrorKind::Forbidden
    } else if kind(&["NOT_FOUND"]) {
        ErrorKind::NotFound
    } else if errors.is_empty() {
        ErrorKind::Unexpected
    } else {
        ErrorKind::Rejected
    };
    let mut said: Vec<String> = errors.iter().map(|e| text(e, "/message").trim().trim_end_matches('.').to_owned()).collect();
    said.iter_mut().filter(|line| line.is_empty()).for_each(|line| *line = "an error without words".to_owned());
    said.dedup();
    said.truncate(3);
    (kind, said)
}

pub(crate) fn person(login: &str) -> Person {
    Person { id: login.to_owned(), name: login.to_owned(), unique: login.to_owned() }
}

/// The login of an account. An account that was removed has none, and GitHub shows it as "ghost".
pub(crate) fn login_of(account: Option<&Value>) -> String {
    let login = account.map(|a| text(a, "/login")).unwrap_or_default();
    if login.is_empty() { "ghost".to_owned() } else { login }
}

/// A number of GitHub can have 64 bits, and the app keeps 32. The low half still tells the comments of
/// one conversation apart. Before a write the list is read again to find the whole number.
pub(crate) fn fold(id: u64) -> u32 {
    id as u32
}

/// A number, or a number in a text as GraphQL writes the large ones.
pub(crate) fn whole(value: &Value, path: &str) -> Option<u64> {
    let value = value.pointer(path)?;
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

/// The revision of something: the second of its last change.
pub(crate) fn revision(when: &str) -> u32 {
    millis(when).and_then(|at| u32::try_from(at / 1000).ok()).unwrap_or_default()
}

/// A time as GitHub takes it, without a part of a second.
pub(crate) fn second(at: i64) -> String {
    format!("{}Z", iso(at).split('.').next().unwrap_or_default())
}

/// The answer of another thread. A panic there goes on here.
pub(crate) fn wait<T>(running: ScopedJoinHandle<T>) -> T {
    running.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// The part of the service that a repository has switched off answers with 410.
pub(crate) fn switched_off<T: Default>(result: Result<T, AdoError>) -> Result<T, AdoError> {
    match result {
        Err(error) if error.status == Some(410) => Ok(T::default()),
        other => other,
    }
}

pub(crate) fn assigned_to_me(hub: &Hub, issue: &Value) -> bool {
    list(issue, "assignees").iter().any(|a| hub.is_me(&login_of(Some(a))))
}

/// Whether the account is chosen for this place. Without a choice every account counts.
pub(crate) fn is_chosen(found: &Import, hub: &Hub, code: bool) -> bool {
    let Some(place) = found.routes.iter().find(|p| p.is(&hub.connection.org, &hub.connection.project)) else { return true };
    let account = if code { &place.code } else { &place.work };
    account.as_ref().is_some_and(|a| hub.is_me(a))
}
