use serde_json::json;

use crate::accounts::account_book::{Access, Finding, Reach};
use crate::accounts::account_desk::Trouble;
use crate::accounts::credentials::{Connection, Secret};
use crate::accounts::session::{BASE, Session, sign_in};
use crate::ado_http::client::{AdoError, ErrorKind, Transport, segment};
use crate::ado_http::read_helpers::{CODE, WORK, par_map};
use crate::pull_requests::read_pr_lists::pull_requests_in;

const TEAMS: &str = "Project and Team (read)";
const BUILD: &str = "Build (read)";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    pub id: String,
    pub org: String,
    pub account: String,
    pub display_name: String,
    pub listing: Finding,
    pub projects: Vec<String>,
    pub access: Vec<Access>,
}

impl Verdict {
    pub fn score(&self) -> usize {
        self.access.iter().flat_map(|a| [&a.work, &a.code, &a.build]).chain([&self.listing]).filter(|f| f.ok()).count()
    }
}

pub fn verify_with(transport: &dyn Transport, org: &str, token: &Secret, projects: &[String]) -> Result<Verdict, Trouble> {
    let connection = Connection { key: org.to_owned(), org: org.to_owned(), project: String::new(), token: token.clone(), account: None };
    let session = sign_in(transport, &connection).map_err(|error| no_identity(&error, org))?;
    let listed = crate::work_items::read_item_lists::projects(&session);
    let listing = finding(&listed, TEAMS);
    let mut names = listed.unwrap_or_default();
    names.sort_by_key(|n| n.to_lowercase());
    let access = if projects.is_empty() {
        vec![access(&session, None, names.first().map(String::as_str))]
    } else {
        par_map(projects, |project| access(&session, Some(project), Some(project)))
    };
    let identity = session.identity;
    Ok(Verdict {
        id: identity.id,
        org: org.to_owned(),
        account: identity.sign_in_name,
        display_name: identity.display_name,
        listing,
        projects: names,
        access,
    })
}

pub fn projects_with_pull_requests(transport: &dyn Transport, org: &str, token: &Secret, names: &[String], ids: &[&str]) -> Vec<String> {
    let connection = Connection { key: org.to_owned(), org: org.to_owned(), project: String::new(), token: token.clone(), account: None };
    let Ok(session) = sign_in(transport, &connection) else { return Vec::new() };
    let has = |name: &str, id: &str, role| pull_requests_in(&session, Some(name), id, role).is_ok_and(|found| !found.is_empty());
    let busy = par_map(names, |name| ids.iter().any(|id| ["reviewerId", "creatorId"].iter().any(|role| has(name, id, role))));
    names.iter().zip(busy).filter(|(_, busy)| *busy).map(|(name, _)| name.clone()).collect()
}

fn access(session: &Session, project: Option<&str>, build: Option<&str>) -> Access {
    let base = format!("{BASE}/{}", session.connection.org);
    let scope = project.map(|p| format!("/{}", segment(p))).unwrap_or_default();
    let client = &session.client;
    let query = json!({ "query": "SELECT [System.Id] FROM WorkItems WHERE [System.Id] = 1" });
    let work = client.post_read(&format!("{base}{scope}/_apis/wit/wiql?$top=1&api-version=7.1"), &query, "test work items", WORK);
    let code = client.get_json(
        &format!("{base}{scope}/_apis/git/pullrequests?searchCriteria.status=active&$top=1&api-version=7.1"),
        "test code",
        CODE,
    );
    let build = match build {
        Some(name) => {
            let url = format!("{base}/{}/_apis/build/definitions?$top=1&api-version=7.1", segment(name));
            finding(&client.get_json(&url, "test build", BUILD), BUILD)
        }
        None => Finding::untested("Build needs a project. The app tests it after you choose one."),
    };
    Access { project: project.unwrap_or_default().to_owned(), work: finding(&work, WORK), code: finding(&code, CODE), build }
}

fn finding<T>(result: &Result<T, AdoError>, scope: &str) -> Finding {
    let Err(error) = result else { return Finding::reads() };
    let (reach, note) = match error.status {
        Some(401) => (
            Reach::NoAccess,
            format!(
                "HTTP 401. The PAT signs in, so it probably has no scope {scope}. Edit the PAT on the token page, add the scope, then check again."
            ),
        ),
        Some(403) => (
            Reach::NoAccess,
            format!("HTTP 403. The account has no permission, or the PAT has no scope {scope}. Ask a project administrator for access."),
        ),
        Some(404) => (
            Reach::NotFound,
            "HTTP 404. The project does not exist, or it is hidden from this account. Check the name, or ask for access.".to_owned(),
        ),
        _ if error.kind == ErrorKind::NotSignedIn => (Reach::Failed, "Azure DevOps sent a sign-in page. Replace the PAT.".to_owned()),
        _ => (Reach::Failed, format!("{}. Check again later.", capital(&error.hint))),
    };
    Finding { reach, note }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn no_identity(error: &AdoError, org: &str) -> Trouble {
    let create = format!("Copy the PAT again, or create a new one for {org} on the token page.");
    match (error.status, error.kind) {
        (Some(401 | 403), _) => Trouble::new(
            format!(
                "HTTP {}. Azure DevOps refused the PAT for {org}. It is wrong, expired, revoked, or made for another organization.",
                error.status.unwrap_or_default()
            ),
            create,
        ),
        (Some(404), _) => Trouble::new(
            format!("HTTP 404. The organization {org} does not exist, or it is hidden from this account."),
            "Check the organization name.",
        ),
        (_, ErrorKind::NotSignedIn) => {
            Trouble::new(format!("Azure DevOps did not accept the PAT for {org} and sent a sign-in page."), create)
        }
        (_, ErrorKind::Network) => Trouble::new(format!("{}.", capital(&error.hint)), "Check the network connection, then verify again."),
        _ => Trouble::new(format!("{}.", capital(&error.hint)), "Try again later."),
    }
}
