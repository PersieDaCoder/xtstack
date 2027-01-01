//! The services that XTStack can connect to, and the names of their places.
//!
//! A place has an `org` and a `project`. For Azure DevOps `org` is the organization, as it always was.
//! The other services count their items for each repository or project, so there `org` names that
//! space, with the service in front. An item is then still known by `org` and `id`:
//!
//! | Service | `org` | `project` |
//! |---|---|---|
//! | Azure DevOps | `contoso` | `Alpha` |
//! | GitHub | `github:owner/repo` | `repo` |
//! | GitLab | `gitlab:host/group/repo` | `repo` |
//! | Jira | `jira:host/KEY` | `KEY` |

use serde::{Deserialize, Serialize};
use url::Url;

use crate::ado_http::client::segment;
use crate::model::PrKey;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Provider {
    #[default]
    AzureDevOps,
    GitHub,
    GitLab,
    Jira,
}

/// What a service has. A screen that needs something else is not offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Abilities {
    pub items: bool,
    pub code: bool,
    /// Sprints, or what comes closest: milestones.
    pub sprints: bool,
    /// Work item queries in WIQL.
    pub queries: bool,
    /// Hours and dates on an item, so that a missing plan can be shown.
    pub plan: bool,
    /// Files and pictures can be sent from XTStack.
    pub files: bool,
}

/// Where a typed address points to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub org: String,
    pub project: String,
}

impl Provider {
    pub const ALL: [Provider; 4] = [Provider::AzureDevOps, Provider::GitHub, Provider::GitLab, Provider::Jira];

    pub fn of(org: &str) -> Provider {
        match org.split_once(':').map(|(scheme, _)| scheme.to_ascii_lowercase()).as_deref() {
            Some("github") => Provider::GitHub,
            Some("gitlab") => Provider::GitLab,
            Some("jira") => Provider::Jira,
            _ => Provider::AzureDevOps,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Provider::AzureDevOps => "Azure DevOps",
            Provider::GitHub => "GitHub",
            Provider::GitLab => "GitLab",
            Provider::Jira => "Jira",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Provider::AzureDevOps => "azure-devops",
            Provider::GitHub => "github",
            Provider::GitLab => "gitlab",
            Provider::Jira => "jira",
        }
    }

    pub fn abilities(self) -> Abilities {
        match self {
            Provider::AzureDevOps => Abilities { items: true, code: true, sprints: true, queries: true, plan: true, files: true },
            Provider::GitHub => Abilities { items: true, code: true, sprints: true, queries: false, plan: false, files: false },
            Provider::GitLab => Abilities { items: true, code: true, sprints: true, queries: false, plan: false, files: true },
            Provider::Jira => Abilities { items: true, code: false, sprints: true, queries: false, plan: false, files: false },
        }
    }

    /// What the service calls a pull request.
    pub fn pull_name(self) -> &'static str {
        if self == Provider::GitLab { "Merge request" } else { "Pull request" }
    }

    /// What the service calls the secret that signs in.
    pub fn token_name(self) -> &'static str {
        if self == Provider::AzureDevOps { "PAT" } else { "token" }
    }

    /// What one `org` is on the service.
    pub fn space_name(self) -> &'static str {
        match self {
            Provider::AzureDevOps => "organization",
            Provider::GitHub => "repository",
            Provider::GitLab | Provider::Jira => "project",
        }
    }

    /// What the service calls an item.
    pub fn item_name(self) -> &'static str {
        match self {
            Provider::AzureDevOps => "Work item",
            _ => "Issue",
        }
    }
}

/// The part of `org` after the service: `owner/repo`, or the organization itself.
pub fn bare(org: &str) -> &str {
    match Provider::of(org) {
        Provider::AzureDevOps => org,
        _ => org.split_once(':').map_or(org, |(_, rest)| rest),
    }
}

/// The host of the service and the path below it: `gitlab.com` and `group/repo`.
pub fn host_and_path(org: &str) -> (&str, &str) {
    match Provider::of(org) {
        Provider::AzureDevOps => ("dev.azure.com", org),
        Provider::GitHub => ("github.com", bare(org)),
        Provider::GitLab | Provider::Jira => bare(org).split_once('/').unwrap_or((bare(org), "")),
    }
}

/// How a place shows: `contoso / Alpha`, `owner/repo`, `group/repo` or `KEY`.
pub fn place_name(org: &str, project: &str) -> String {
    match Provider::of(org) {
        Provider::AzureDevOps => format!("{org} / {project}"),
        _ => host_and_path(org).1.to_owned(),
    }
}

/// How the owner of a place shows, for a column or a line with little room.
pub fn org_name(org: &str) -> &str {
    match Provider::of(org) {
        Provider::AzureDevOps => org,
        _ => host_and_path(org).1,
    }
}

/// How an item shows: `KEY-12` in Jira, the number elsewhere.
pub fn item_name(org: &str, id: u32) -> String {
    match Provider::of(org) {
        Provider::Jira => format!("{}-{id}", host_and_path(org).1),
        _ => id.to_string(),
    }
}

/// The number that the user knows a version of an item by. Elsewhere `rev` is only a time, see `WorkItem.rev`.
pub fn revision(org: &str, rev: u32) -> Option<u32> {
    (Provider::of(org) == Provider::AzureDevOps).then_some(rev)
}

/// One token serves every place of an account on the same service, except in Azure DevOps, where a
/// PAT belongs to one organization.
pub fn token_scope(org: &str) -> String {
    match Provider::of(org) {
        Provider::AzureDevOps => org.to_lowercase(),
        provider => format!("{}:{}", provider.key(), host_and_path(org).0).to_lowercase(),
    }
}

fn path_of(path: &str) -> String {
    path.split('/').map(segment).collect::<Vec<_>>().join("/")
}

/// The page of an item in the browser.
pub fn item_page(org: &str, project: &str, id: u32) -> String {
    let (host, path) = host_and_path(org);
    match Provider::of(org) {
        Provider::AzureDevOps => format!("https://{host}/{}/{}/_workitems/edit/{id}", segment(org), segment(project)),
        Provider::GitHub => format!("https://{host}/{}/issues/{id}", path_of(path)),
        Provider::GitLab => format!("https://{host}/{}/-/issues/{id}", path_of(path)),
        Provider::Jira => format!("https://{host}/browse/{}-{id}", segment(path)),
    }
}

/// The page of a repository in the browser. `rest` is a path below it.
pub fn repo_page(org: &str, project: &str, repo: &str, rest: &str) -> String {
    let (host, path) = host_and_path(org);
    match Provider::of(org) {
        Provider::AzureDevOps => format!("https://{host}/{}/{}/_git/{}/{rest}", segment(org), segment(project), segment(repo)),
        _ => format!("https://{host}/{}/{rest}", path_of(path)),
    }
}

/// The page of a pull request in the browser.
pub fn pull_page(org: &str, project: &str, repo: &str, id: u32) -> String {
    let rest = match Provider::of(org) {
        Provider::AzureDevOps => format!("pullrequest/{id}"),
        Provider::GitHub => format!("pull/{id}"),
        Provider::GitLab | Provider::Jira => format!("-/merge_requests/{id}"),
    };
    repo_page(org, project, repo, &rest)
}

pub fn pull_page_of(key: &PrKey) -> String {
    pull_page(&key.place.org, &key.place.project, &key.repo, key.id)
}

/// The page where the user makes a token.
pub fn token_page(org: &str) -> String {
    match Provider::of(org) {
        Provider::AzureDevOps => format!("https://dev.azure.com/{org}/_usersSettings/tokens"),
        Provider::GitHub => "https://github.com/settings/personal-access-tokens/new".to_owned(),
        Provider::GitLab => format!("https://{}/-/user_settings/personal_access_tokens", host_and_path(org).0),
        Provider::Jira => "https://id.atlassian.com/manage-profile/security/api-tokens".to_owned(),
    }
}

/// The scopes that a token needs: name, access, use.
pub fn token_scopes(provider: Provider) -> &'static [(&'static str, &'static str, &'static str)] {
    match provider {
        Provider::AzureDevOps => &crate::accounts::account_book::SCOPES,
        Provider::GitHub => &[
            ("Issues", "Read and write", "My work, Sprint"),
            ("Pull requests", "Read and write", "Pull requests"),
            ("Contents", "Read and write", "Changed files, branches, merge"),
            ("Commit statuses", "Read", "Checks from other services"),
            ("Metadata", "Read", "The list of repositories"),
        ],
        Provider::GitLab => &[("api", "Select", "Issues, merge requests and files")],
        Provider::Jira => &[("API token", "Without scopes", "Issues and sprints. It has the rights of your account")],
    }
}

fn host_name(host: &str) -> bool {
    let part =
        |p: &str| !p.is_empty() && !p.starts_with('-') && !p.ends_with('-') && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    host.contains('.') && host.split('.').all(part)
}

fn slug(part: &str) -> bool {
    !part.is_empty() && part != "." && part != ".." && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn jira_key(key: &str) -> bool {
    key.len() > 1 && key.as_bytes()[0].is_ascii_alphabetic() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Reads what the user typed for this service: a URL, the short form, or the `org` of a place.
pub fn parse_spot(provider: Provider, typed: &str) -> Result<Spot, &'static str> {
    let typed = typed.trim().trim_end_matches('/');
    let typed = match typed.split_once(':') {
        Some((_, rest)) if provider != Provider::AzureDevOps && Provider::of(typed) == provider => rest,
        _ => typed,
    };
    let rest = typed.strip_prefix("git@").map(|r| r.replacen(':', "/", 1));
    let rest = rest.as_deref().unwrap_or(typed);
    let rest = rest.split_once("://").map_or(rest, |(_, rest)| rest);
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    // A clone address can hold a user name before the host.
    let rest = match rest.split_once('/') {
        Some((host, path)) if host.contains('@') => format!("{}/{path}", host.rsplit('@').next().unwrap_or_default()),
        _ => rest.to_owned(),
    };
    let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    let repo = |name: &str| name.strip_suffix(".git").unwrap_or(name).to_owned();
    match provider {
        Provider::AzureDevOps => {
            let address = crate::accounts::account_book::parse_address(typed)?;
            Ok(Spot { org: address.org, project: address.project.unwrap_or_default() })
        }
        Provider::GitHub => {
            const WANTED: &str = "Use owner/repository, or the address of the repository on github.com.";
            let parts = match parts.first() {
                Some(host) if ["github.com", "www.github.com"].contains(&host.to_ascii_lowercase().as_str()) => &parts[1..],
                Some(host) if typed.contains("://") || typed.starts_with("git@") || host_name(host) && parts.len() > 2 => {
                    return Err(WANTED);
                }
                _ => &parts[..],
            };
            let [owner, name, ..] = parts else { return Err(WANTED) };
            let name = repo(name);
            if !slug(owner) || !slug(&name) {
                return Err(WANTED);
            }
            Ok(Spot { org: format!("github:{owner}/{name}"), project: name })
        }
        Provider::GitLab => {
            const WANTED: &str = "Use the address of the project, such as gitlab.com/group/project.";
            let (host, path) = match parts.split_first() {
                Some((host, path)) if host_name(host) => (host.to_ascii_lowercase(), path),
                _ if typed.contains("://") => return Err(WANTED),
                _ => ("gitlab.com".to_owned(), &parts[..]),
            };
            // `/-/` starts the pages of a project.
            let path: Vec<String> = path.iter().take_while(|p| **p != "-").map(|p| repo(p)).collect();
            if path.len() < 2 || !path.iter().all(|p| slug(p)) {
                return Err(WANTED);
            }
            Ok(Spot { org: format!("gitlab:{host}/{}", path.join("/")), project: path.last().cloned().unwrap_or_default() })
        }
        Provider::Jira => {
            const WANTED: &str = "Use the site and the project key, such as example.atlassian.net/KEY.";
            let Some((host, path)) = parts.split_first().filter(|(host, _)| host_name(host)) else { return Err(WANTED) };
            let after = |name: &str| path.iter().position(|p| *p == name).and_then(|at| path.get(at + 1)).copied();
            let named = after("projects").or_else(|| after("browse")).or_else(|| path.first().copied()).unwrap_or_default();
            // An issue key is a project key and a number.
            let key = named.split('-').next().unwrap_or_default();
            if !jira_key(key) {
                return Err(WANTED);
            }
            let key = key.to_ascii_uppercase();
            Ok(Spot { org: format!("jira:{}/{key}", host.to_ascii_lowercase()), project: key })
        }
    }
}

/// The service of a typed address, when its host or the name in front says it. A repository may have
/// the name of another service, so the path does not count.
pub fn guess(typed: &str) -> Option<Provider> {
    let typed = typed.trim();
    if Provider::of(typed) != Provider::AzureDevOps {
        return Some(Provider::of(typed));
    }
    let rest = typed.split_once("://").map_or(typed, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().and_then(|host| host.rsplit('@').next()).unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default().to_ascii_lowercase();
    let on = |name: &str| host == name || host.strip_suffix(name).is_some_and(|front| front.ends_with('.'));
    if on("dev.azure.com") || on("visualstudio.com") {
        Some(Provider::AzureDevOps)
    } else if on("github.com") {
        Some(Provider::GitHub)
    } else if host.contains('.') && host.contains("gitlab") {
        Some(Provider::GitLab)
    } else if on("atlassian.net") {
        Some(Provider::Jira)
    } else {
        None
    }
}

/// Reads an address without a chosen service. A name alone is an Azure DevOps organization.
pub fn parse_any(typed: &str) -> Result<Spot, &'static str> {
    match guess(typed) {
        None if typed.contains("://") => Err(
            "XTStack does not know the service of this address. Use github:owner/repo, gitlab:host/group/project, jira:host/KEY, or an Azure DevOps address.",
        ),
        provider => parse_spot(provider.unwrap_or_default(), typed),
    }
}

/// An item or a pull request that an address names: its `org`, its number, and if it is a pull request.
pub fn parse_page(typed: &str) -> Option<(String, u32, bool)> {
    let url = Url::parse(typed.trim()).ok().filter(|u| u.scheme() == "https")?;
    let provider = guess(url.host_str()?).filter(|p| *p != Provider::AzureDevOps)?;
    let parts: Vec<&str> = url.path_segments()?.filter(|p| !p.is_empty()).collect();
    if provider == Provider::Jira {
        let chosen = url.query_pairs().find(|(name, _)| name == "selectedIssue").map(|(_, key)| key.into_owned());
        let named = parts.iter().position(|p| *p == "browse").and_then(|at| parts.get(at + 1)).map(|key| (*key).to_owned());
        let issue = chosen.or(named)?;
        let (key, id) = issue.split_once('-')?;
        let spot = parse_spot(provider, &format!("{}/{key}", url.host_str()?)).ok()?;
        return Some((spot.org, id.parse().ok()?, false));
    }
    // Two names come first, and a repository may be called `issues`.
    let at = 2 + parts.iter().skip(2).position(|p| ["issues", "pull", "merge_requests", "work_items"].contains(p))?;
    let id = parts.get(at + 1)?.parse().ok()?;
    let spot = parse_spot(provider, &format!("{}/{}", url.host_str()?, parts[..at].join("/"))).ok()?;
    Some((spot.org, id, matches!(parts[at], "pull" | "merge_requests")))
}
