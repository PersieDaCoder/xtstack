//! One token on one project of GitLab, and the account that the token belongs to.

use serde_json::Value;

use crate::accounts::account_book::{Access, Finding, Reach};
use crate::accounts::account_desk::Trouble;
use crate::accounts::check_access::Verdict;
use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::ado_http::read_helpers::{KINDS_KEPT, PROJECTS_KEPT, is_refused, par_map, text};
use crate::connectors::connector::Asked;
use crate::connectors::provider::{host_and_path, token_scope};
use crate::connectors::rest_client::{RestClient, Sign};
use crate::data::write_dispatch::no_account;
use crate::data::write_errors::{PlanError, WriteError};
use crate::dates::millis;
use crate::model::{Person, Project};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct User {
    pub(crate) id: u64,
    pub(crate) username: String,
    pub(crate) name: String,
}

pub(crate) struct Desk<'a> {
    pub(crate) rest: RestClient<'a>,
    pub(crate) connection: &'a Connection,
    pub(crate) me: User,
    /// `/projects/group%2Frepo`
    root: String,
}

impl<'a> Desk<'a> {
    fn new(web: &'a dyn Transport, connection: &'a Connection, me: User) -> Self {
        let root = format!("/projects/{}", segment(host_and_path(&connection.org).1));
        Self { rest: client(web, connection), connection, me, root }
    }

    pub(crate) fn org(&self) -> &str {
        &self.connection.org
    }

    pub(crate) fn project(&self) -> &str {
        if self.connection.project.is_empty() { last_name(self.org()) } else { &self.connection.project }
    }

    pub(crate) fn place(&self) -> Project {
        Project { org: self.org().to_owned(), project: self.project().to_owned(), account: self.me.username.clone() }
    }

    /// A path below the project.
    pub(crate) fn at(&self, rest: &str) -> String {
        format!("{}{rest}", self.root)
    }

    pub(crate) fn get(&self, rest: &str, operation: &'static str) -> Result<Value, AdoError> {
        self.rest.get(&self.at(rest), operation)
    }

    pub(crate) fn list(&self, rest: &str, operation: &'static str) -> Result<Vec<Value>, AdoError> {
        self.rest.list(&self.at(rest), operation)
    }

    /// The page of the project. Uploaded files are below it.
    pub(crate) fn page(&self) -> String {
        let (host, path) = host_and_path(self.org());
        format!("https://{host}/{path}")
    }

    pub(crate) fn is_me(&self, user: Option<&Value>) -> bool {
        user.and_then(|u| u.get("id")).and_then(Value::as_u64) == Some(self.me.id)
    }

    /// The project with its rules for merge requests.
    pub(crate) fn settings(&self) -> Result<Value, AdoError> {
        self.rest.remembered("gitlab project", "", PROJECTS_KEPT, || self.get("", "read the project"))
    }

    /// The username behind the id of a mention.
    pub(crate) fn username(&self, id: &str) -> Option<String> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let read = || self.rest.get(&format!("/users/{id}"), "read a person").map(|u| text(&u, "/username"));
        self.rest.remembered("gitlab username", id, KINDS_KEPT, read).ok().filter(|name| !name.is_empty())
    }
}

fn last_name(org: &str) -> &str {
    org.rsplit('/').next().unwrap_or_default()
}

fn client<'a>(web: &'a dyn Transport, connection: &'a Connection) -> RestClient<'a> {
    RestClient::new(web, connection, format!("https://{}/api/v4", host_and_path(&connection.org).0), Sign::Bearer)
}

/// The same host without `/api/v4`, for pictures and for GraphQL.
pub(crate) fn host_client<'a>(web: &'a dyn Transport, connection: &'a Connection) -> RestClient<'a> {
    RestClient::new(web, connection, format!("https://{}", host_and_path(&connection.org).0), Sign::Bearer)
}

fn who(rest: &RestClient) -> Result<User, AdoError> {
    let read = || {
        let value = rest.get("/user", "sign in")?;
        let id = value.get("id").and_then(Value::as_u64);
        let user = id.map(|id| User { id, username: text(&value, "/username"), name: text(&value, "/name") });
        user.filter(|u| !u.username.is_empty())
            .ok_or_else(|| rest.error(ErrorKind::NotSignedIn, "sign in", "the reply names no account. Check the host in Accounts"))
    };
    rest.remembered("gitlab user", "", KINDS_KEPT, read)
}

fn sign_in<'a>(web: &'a dyn Transport, connection: &'a Connection) -> Result<Desk<'a>, AdoError> {
    who(&client(web, connection)).map(|me| Desk::new(web, connection, me))
}

/// A desk for each project. One token is asked once who it is, for all its projects.
pub(crate) fn desks<'a>(web: &'a dyn Transport, connections: &[&'a Connection]) -> (Vec<Desk<'a>>, Vec<(&'a Connection, AdoError)>) {
    open(web, connections, false)
}

/// Desks that never wait: the pulse asks again soon.
pub(crate) fn quick_desks<'a>(web: &'a dyn Transport, connections: &[&'a Connection]) -> (Vec<Desk<'a>>, Vec<(&'a Connection, AdoError)>) {
    open(web, connections, true)
}

fn open<'a>(web: &'a dyn Transport, connections: &[&'a Connection], once: bool) -> (Vec<Desk<'a>>, Vec<(&'a Connection, AdoError)>) {
    let same = |a: &Connection, b: &Connection| a.token == b.token && token_scope(&a.org) == token_scope(&b.org);
    let mut tokens: Vec<&'a Connection> = Vec::new();
    for connection in connections {
        if !tokens.iter().any(|t| same(t, connection)) {
            tokens.push(connection);
        }
    }
    let known = par_map(&tokens, |connection| {
        let rest = client(web, connection);
        who(&if once { rest.once() } else { rest })
    });
    let (mut out, mut failed) = (Vec::new(), Vec::new());
    for connection in connections {
        let Some(at) = tokens.iter().position(|t| same(t, connection)) else { continue };
        match &known[at] {
            Ok(me) => {
                let desk = Desk::new(web, connection, me.clone());
                out.push(if once { Desk { rest: desk.rest.once(), ..desk } } else { desk });
            }
            Err(error) => failed.push((*connection, error.clone())),
        }
    }
    (out, failed)
}

/// The account that is chosen for the work items or the code of the project. Any account when none is chosen.
pub(crate) fn is_routed(found: &Import, desk: &Desk, code: bool) -> bool {
    let Some(place) = found.routes.iter().find(|p| p.is(desk.org(), desk.project())) else { return true };
    let account = if code { &place.code } else { &place.work };
    account.as_ref().is_some_and(|a| a.eq_ignore_ascii_case(&desk.me.username))
}

/// Reads with the account of the place first, and then with the others that see the project.
pub(crate) fn first<'a, T>(
    web: &'a dyn Transport,
    found: &'a Import,
    place: &Project,
    code: bool,
    read: impl Fn(&Desk<'a>) -> Result<T, AdoError>,
) -> Result<(T, Desk<'a>), String> {
    let options: Vec<&Connection> = found.connections.iter().filter(|c| c.org.eq_ignore_ascii_case(&place.org)).collect();
    if options.is_empty() {
        return Err(format!("no token for {}. Add it in Accounts.", crate::connectors::provider::org_name(&place.org)));
    }
    let (mut desks, failed) = desks(web, &options);
    desks.sort_by_key(|d| (!d.me.username.eq_ignore_ascii_case(&place.account), !is_routed(found, d, code)));
    let mut reasons: Vec<String> = Vec::new();
    for desk in desks {
        match read(&desk) {
            Ok(value) => return Ok((value, desk)),
            Err(error) => {
                let stop = !is_refused(&error);
                reasons.push(error.to_string());
                if stop {
                    break;
                }
            }
        }
    }
    reasons.extend(failed.iter().map(|(_, error)| error.to_string()));
    reasons.dedup();
    Err(reasons.join("; "))
}

/// Writes only with the account of the place, and only when it is the one that is chosen for the project.
pub(crate) fn pen<'a>(web: &'a dyn Transport, found: &'a Import, place: &Project, code: bool) -> Result<Desk<'a>, WriteError> {
    let other = found.writer(&place.org, &place.project, code).filter(|a| !a.account.eq_ignore_ascii_case(&place.account));
    if let Some(acting) = other {
        return Err(PlanError::WrongAccount { project: place.project.clone(), account: acting.account }.into());
    }
    let here = |c: &&Connection| {
        c.org.eq_ignore_ascii_case(&place.org) && c.account.as_deref().is_none_or(|a| a.eq_ignore_ascii_case(&place.account))
    };
    let mut failed = None;
    for connection in found.connections.iter().filter(here) {
        match sign_in(web, connection) {
            Ok(desk) if desk.me.username.eq_ignore_ascii_case(&place.account) => return Ok(desk),
            Ok(_) => {}
            Err(error) => failed = failed.or(Some(error)),
        }
    }
    Err(failed.unwrap_or_else(|| no_account(place)).into())
}

pub(crate) fn person(value: &Value) -> Person {
    let id = value.get("id").and_then(Value::as_u64).map(|id| id.to_string()).unwrap_or_default();
    Person { id, name: text(value, "/name"), unique: text(value, "/username") }
}

/// Numbers of comments and pipelines are longer than the ids of XTStack. The lower half names one of
/// them inside one issue or merge request, where the long number is looked up again before a write.
pub(crate) fn short(id: u64) -> u32 {
    (id & u64::from(u32::MAX)) as u32
}

pub(crate) fn seconds(iso: &str) -> u32 {
    millis(iso).and_then(|at| u32::try_from(at / 1000).ok()).unwrap_or_default()
}

/// A day of GitLab in the form of the other services.
pub(crate) fn day(value: &Value, path: &str) -> Option<String> {
    let day = text(value, path);
    crate::dates::Day::from_iso(&day).map(|day| format!("{day}T00:00:00Z"))
}

fn finding<T>(result: &Result<T, AdoError>) -> Finding {
    let Err(error) = result else { return Finding::reads() };
    let (reach, note) = match error.status {
        Some(401 | 403) => (
            Reach::NoAccess,
            "The token has no scope for this, the account has no permission, or it is off in the project. The token needs the scope api.",
        ),
        Some(404) => (Reach::NotFound, "The project does not exist, or it is hidden from this account. Check the path."),
        _ => return Finding { reach: Reach::Failed, note: format!("{}. Check again later.", error.hint) },
    };
    Finding { reach, note: format!("HTTP {}. {note}", error.status.unwrap_or_default()) }
}

pub(crate) fn verify(web: &dyn Transport, asked: &Asked) -> Result<Verdict, Trouble> {
    let account = asked.account.map(str::to_owned);
    let connection =
        Connection { key: asked.org.to_owned(), org: asked.org.to_owned(), project: String::new(), token: asked.token.clone(), account };
    let (host, path) = host_and_path(asked.org);
    if path.is_empty() {
        return Err(Trouble::new("The project is missing.", "Enter the project, such as gitlab.com/group/project."));
    }
    let me = who(&client(web, &connection)).map_err(|error| match (error.status, error.kind) {
        (Some(401 | 403), _) => Trouble::new(
            format!("HTTP {}. GitLab at {host} refused the token. It is wrong, expired or revoked.", error.status.unwrap_or_default()),
            "Copy the token again, or create a new one with the scope api.",
        ),
        (_, ErrorKind::Network) => Trouble::new(format!("{host} did not answer: {}.", error.hint), "Check the host and the network."),
        _ => Trouble::new(format!("{host} is not GitLab, or it did not answer as expected: {}.", error.hint), "Check the host."),
    })?;
    let desk = Desk::new(web, &connection, me);
    let probes = ["", "/issues?per_page=1", "/merge_requests?per_page=1", "/pipelines?per_page=1"];
    let mut found = par_map(&probes, |path| desk.get(path, "test the access")).into_iter().map(|reply| finding(&reply));
    let mut take = || found.next().unwrap_or_default();
    let (listing, mut work, code, build) = (take(), take(), take(), take());
    // Only personal tokens can be asked for their scopes. Another token stays without this note.
    let scopes = desk.rest.get("/personal_access_tokens/self", "read the scopes of the token");
    let reads_only = |scopes: &Vec<Value>| !scopes.is_empty() && !scopes.iter().any(|s| s == "api");
    if work.ok() && scopes.ok().and_then(|t| t.get("scopes")?.as_array().cloned()).is_some_and(|s| reads_only(&s)) {
        work.note = "The token has no scope api, so it can read but not change anything.".into();
    }
    let project = desk.project().to_owned();
    Ok(Verdict {
        id: desk.me.id.to_string(),
        org: asked.org.to_owned(),
        account: desk.me.username.clone(),
        display_name: desk.me.name.clone(),
        projects: if listing.ok() { vec![project.clone()] } else { Vec::new() },
        listing,
        access: vec![Access { project: asked.projects.first().cloned().unwrap_or(project), work, code, build }],
    })
}
