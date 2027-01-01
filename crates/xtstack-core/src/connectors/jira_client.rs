//! One Jira site with one token: who you are, how to search, and what this site calls its fields.

use serde_json::{Value, json};

use crate::accounts::credentials::{Connection, Import};
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::ado_http::read_helpers::{KINDS_KEPT, PROJECTS_KEPT, list, par_map, text};
use crate::connectors::jira_fields::{Custom, CustomKind};
use crate::connectors::provider::{host_and_path, org_name};
use crate::connectors::rest_client::{PER_PAGE, RestClient, Sign};
use crate::dates::{iso, millis, now};
use crate::model::Project;

const MYSELF: &str = "/rest/api/3/myself";
const PAGES: usize = 10;

pub(crate) struct Site<'a> {
    pub(crate) client: RestClient<'a>,
    pub(crate) connection: &'a Connection,
    pub(crate) host: &'a str,
    /// The key of the project, as in `KEY-12`.
    pub(crate) key: &'a str,
    /// The email that signs in.
    pub(crate) account: String,
    pub(crate) me: Me,
    /// `me` was read some time ago.
    known: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Me {
    pub(crate) id: String,
    pub(crate) name: String,
}

/// What differs from site to site.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shape {
    pub(crate) sprint: Option<String>,
    pub(crate) start: Option<String>,
    /// Id and name, the most important first.
    pub(crate) priorities: Vec<(String, String)>,
    pub(crate) customs: Vec<Custom>,
}

/// A type of issue with its states: id, name and category as Azure DevOps names it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Kind {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) states: Vec<(String, String, String)>,
}

pub(crate) struct Found {
    pub(crate) issues: Vec<Value>,
    /// There are more than the limit.
    pub(crate) cut: bool,
}

impl<'a> Site<'a> {
    pub(crate) fn open(web: &'a dyn Transport, connection: &'a Connection) -> Result<Site<'a>, AdoError> {
        Site::open_with(web, connection, false)
    }

    /// `once`: no request waits or is sent again.
    pub(crate) fn open_with(web: &'a dyn Transport, connection: &'a Connection, once: bool) -> Result<Site<'a>, AdoError> {
        let (host, key) = host_and_path(&connection.org);
        let account = connection.account.as_deref().unwrap_or_default().trim().to_owned();
        let client = RestClient::new(web, connection, format!("https://{host}"), Sign::Basic(account.clone()));
        let client = if once { client.once() } else { client };
        if account.is_empty() {
            return Err(client.error(ErrorKind::NotSignedIn, "sign in", "Jira needs the email of the account. Add it in Accounts"));
        }
        let kept = client.recall::<Me>("jira myself", "");
        let known = kept.is_some();
        let me = match kept {
            Some(me) => me,
            None => myself(&client)?,
        };
        Ok(Site { client, connection, host, key, account, me, known })
    }

    pub(crate) fn place(&self) -> Project {
        Project { org: self.connection.org.clone(), project: self.key.to_owned(), account: self.account.clone() }
    }

    pub(crate) fn issue_key(&self, id: u32) -> String {
        format!("{}-{id}", self.key)
    }

    pub(crate) fn in_project(&self) -> String {
        format!("project = {}", quoted(self.key))
    }

    /// The issues for a query, page by page.
    pub(crate) fn search(&self, jql: &str, fields: &[&str], limit: usize, operation: &'static str) -> Result<Found, AdoError> {
        let mut issues: Vec<Value> = Vec::new();
        let mut token = String::new();
        loop {
            let mut body = json!({"jql": jql, "fields": fields, "maxResults": PER_PAGE.min(limit - issues.len())});
            if !token.is_empty() {
                body["nextPageToken"] = json!(token);
            }
            let mut reply = self.client.ask("/rest/api/3/search/jql", &body, operation)?;
            let next = text(&reply, "/nextPageToken");
            let Some(Value::Array(page)) = reply.get_mut("issues").map(Value::take) else {
                return Err(self.client.error(ErrorKind::Unexpected, operation, "the reply has no issues"));
            };
            let empty = page.is_empty();
            issues.extend(page);
            if next.is_empty() || next == token || empty {
                return Ok(Found { issues, cut: false });
            }
            if issues.len() >= limit {
                return Ok(Found { issues, cut: true });
            }
            token = next;
        }
    }

    /// Jira can answer a token that expired as if nobody signed in: with an empty list and no error.
    /// So an empty list is only true when the token still works.
    pub(crate) fn sure(&self, found: Found) -> Result<Found, AdoError> {
        if found.issues.is_empty() && self.known {
            myself(&self.client)?;
        }
        Ok(found)
    }

    /// One issue with all its fields. An issue that moved to another project is not this issue any more.
    pub(crate) fn issue(&self, id: u32) -> Result<Value, AdoError> {
        let key = self.issue_key(id);
        let value = self.client.get(&format!("/rest/api/3/issue/{}?fields=*all,-comment,-worklog", segment(&key)), "read issue")?;
        let now = text(&value, "/key");
        if now.eq_ignore_ascii_case(&key) {
            return Ok(value);
        }
        let hint = if now.is_empty() { "the reply has no issue".into() } else { format!("{key} moved and is {now} now") };
        Err(self.client.error(if now.is_empty() { ErrorKind::Unexpected } else { ErrorKind::NotFound }, "read issue", hint))
    }

    /// All rows of a list with `startAt`. `name` is where the rows are.
    pub(crate) fn rows(&self, path: &str, name: &str, operation: &'static str) -> Result<Vec<Value>, AdoError> {
        let joint = if path.contains('?') { '&' } else { '?' };
        let mut out: Vec<Value> = Vec::new();
        for _ in 0..PAGES {
            let mut reply = self.client.get(&format!("{path}{joint}startAt={}&maxResults={PER_PAGE}", out.len()), operation)?;
            let Some(Value::Array(rows)) = reply.get_mut(name).map(Value::take) else {
                return Err(self.client.error(ErrorKind::Unexpected, operation, "the reply is not a list"));
            };
            let empty = rows.is_empty();
            out.extend(rows);
            let total = reply.get("total").and_then(Value::as_u64);
            let last = reply.get("isLast").and_then(Value::as_bool).unwrap_or_else(|| total.is_none_or(|total| out.len() as u64 >= total));
            if last || empty {
                break;
            }
        }
        Ok(out)
    }

    pub(crate) fn shape(&self) -> Result<Shape, AdoError> {
        self.client.remembered("jira fields", "", KINDS_KEPT, || {
            let fields = self.client.get("/rest/api/3/field", "read the fields")?;
            let priorities = self.rows("/rest/api/3/priority/search", "values", "read the priorities")?;
            let mut shape =
                Shape { priorities: priorities.iter().map(|p| (text(p, "/id"), text(p, "/name"))).collect(), ..Shape::default() };
            for field in fields.as_array().into_iter().flatten() {
                let (id, name) = (text(field, "/id"), text(field, "/name"));
                let schema = field.get("schema").unwrap_or(&Value::Null);
                if text(schema, "/custom").ends_with(":gh-sprint") {
                    shape.sprint = Some(id);
                } else if let Some(kind) = CustomKind::of(schema) {
                    if kind == CustomKind::Day && name.eq_ignore_ascii_case("Start date") && shape.start.is_none() {
                        shape.start = Some(id);
                    } else {
                        shape.customs.push(Custom { id, kind });
                    }
                }
            }
            Ok(shape)
        })
    }

    /// The types of issue in this project.
    pub(crate) fn kinds(&self) -> Result<Vec<Kind>, AdoError> {
        self.client.remembered("jira kinds", "", KINDS_KEPT, || {
            let reply = self.client.get(&format!("/rest/api/3/project/{}/statuses", segment(self.key)), "read issue types")?;
            let state = |s: &Value| (text(s, "/id"), text(s, "/name"), category(s).to_owned());
            let kind =
                |k: &Value| Kind { id: text(k, "/id"), name: text(k, "/name"), states: list(k, "statuses").iter().map(state).collect() };
            Ok(reply.as_array().into_iter().flatten().map(kind).collect())
        })
    }
}

fn myself(client: &RestClient) -> Result<Me, AdoError> {
    let value = client.get(MYSELF, "sign in")?;
    let me = Me { id: text(&value, "/accountId"), name: text(&value, "/displayName") };
    if me.id.is_empty() {
        return Err(client.error(ErrorKind::NotSignedIn, "sign in", "the reply does not say who you are. Check the address in Accounts"));
    }
    client.remember("jira myself", "", PROJECTS_KEPT, me.clone());
    Ok(me)
}

/// The category of a state with the name that Azure DevOps uses.
pub(crate) fn category(status: &Value) -> &'static str {
    match text(status, "/statusCategory/key").as_str() {
        "done" => "Completed",
        "indeterminate" => "InProgress",
        _ => "Proposed",
    }
}

/// Every connection that signs in. The others go to `errors`.
pub(crate) fn open_all<'a>(
    web: &'a dyn Transport,
    connections: &[&'a Connection],
    once: bool,
    errors: &mut Vec<(&'a Connection, AdoError)>,
) -> Vec<Site<'a>> {
    let mut out = Vec::new();
    for (connection, opened) in connections.iter().zip(par_map(connections, |c| Site::open_with(web, c, once))) {
        match opened {
            Ok(site) => out.push(site),
            Err(error) => errors.push((connection, error)),
        }
    }
    out
}

/// If the work of this place goes through this account.
pub(crate) fn is_routed(found: &Import, connection: &Connection) -> bool {
    let Some(place) = found.routes.iter().find(|p| p.is(&connection.org, &connection.project)) else { return true };
    let account = connection.account.as_deref().unwrap_or_default();
    place.work.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(account))
}

/// Asks the account of the place first, and then the others that know the project. Says which one answered.
pub(crate) fn first<T>(
    web: &dyn Transport,
    found: &Import,
    place: &Project,
    read: impl Fn(&Site) -> Result<T, AdoError>,
) -> Result<(T, String), String> {
    let mut connections: Vec<&Connection> = found.connections.iter().filter(|c| c.org.eq_ignore_ascii_case(&place.org)).collect();
    connections.sort_by_key(|c| !c.account.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&place.account)));
    let mut failed: Vec<String> = Vec::new();
    for connection in connections {
        match Site::open(web, connection).and_then(|site| read(&site).map(|value| (value, site.account))) {
            Ok(done) => return Ok(done),
            Err(error) => {
                let line = error.to_string();
                if !failed.contains(&line) {
                    failed.push(line);
                }
            }
        }
    }
    if failed.is_empty() {
        failed.push(format!("no account can read {} in Jira. Add it in Accounts", org_name(&place.org)));
    }
    Err(failed.join("; "))
}

/// A text for JQL, in quotes.
pub(crate) fn quoted(text: &str) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    format!("\"{}\"", clean.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The words for `~` in JQL. The signs of its search language are left out.
pub(crate) fn plain_words(text: &str) -> String {
    let clean: String = text.chars().map(|c| if c.is_alphanumeric() || "_-.@'".contains(c) { c } else { ' ' }).collect();
    // A dash before a word means "without" there.
    clean.split_whitespace().map(|w| w.trim_matches(['-', '.', '\''])).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// A query for the changes since a moment. JQL reads a clock time in the time zone of the user, so this counts minutes back.
pub(crate) fn updated_since(since: &str) -> String {
    let back = millis(since).map_or(24 * 60, |at| (now() - at).max(0) / 60_000 + 1);
    format!("updated >= -{back}m")
}

/// The time of Jira, `2026-01-05T09:12:11.000+0700`, as the app keeps it. A day without a time stays a day.
pub(crate) fn moment(when: &str) -> String {
    if when.len() <= 10 || !when.is_ascii() {
        return when.to_owned();
    }
    let zone = &when[when.len() - 5..];
    let short = zone.starts_with(['+', '-']) && zone[1..].bytes().all(|b| b.is_ascii_digit());
    let full = if short { format!("{}:{}", &when[..when.len() - 2], &when[when.len() - 2..]) } else { when.to_owned() };
    millis(&full).map_or_else(|| when.to_owned(), iso)
}

/// The revision of an issue or a comment: the second of its last change.
pub(crate) fn revision(when: &str) -> u32 {
    millis(&moment(when)).and_then(|at| u32::try_from(at / 1000).ok()).unwrap_or_default()
}
