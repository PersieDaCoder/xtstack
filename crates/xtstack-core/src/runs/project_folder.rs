//! Tells if a git clone belongs to a project, from the address of its `origin`.

use crate::connectors::provider::{Provider, parse_spot};
use crate::runs::run_model::RunPlace;
use crate::work_items::search_items::parse_remote;

/// The address of `origin` in the text of a `.git/config`, without a password, a token or a port.
pub fn origin_in(config: &str) -> Option<String> {
    let mut here = false;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            here = line.replace(char::is_whitespace, "").eq_ignore_ascii_case("[remote\"origin\"]");
        } else if here
            && let Some((name, value)) = line.split_once('=')
            && name.trim().eq_ignore_ascii_case("url")
        {
            return Some(clean(value.trim().trim_matches('"')));
        }
    }
    None
}

fn clean(address: &str) -> String {
    let Some((scheme, rest)) = address.split_once("://") else { return address.to_owned() };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (sign_in, host) = host.rsplit_once('@').map_or((None, host), |(sign_in, host)| (Some(sign_in), host));
    let host = host.split_once(':').map_or(host, |(host, _)| host);
    // The user of SSH is a fixed word such as `git`. In HTTPS it can be a token.
    let user = sign_in.filter(|_| scheme == "ssh").and_then(|s| s.split(':').next()).map(|user| format!("{user}@")).unwrap_or_default();
    format!("{scheme}://{user}{host}/{path}")
}

/// True if this is a repository of the project. Jira has no code, so nothing is.
pub fn is_origin(origin: &str, place: &RunPlace) -> bool {
    match Provider::of(&place.org) {
        Provider::AzureDevOps => parse_remote(origin).is_some_and(|remote| {
            remote.org.eq_ignore_ascii_case(&place.org)
                && remote.project.eq_ignore_ascii_case(&place.project)
                && place.repo.as_ref().is_none_or(|repo| remote.repo.eq_ignore_ascii_case(repo))
        }),
        provider @ (Provider::GitHub | Provider::GitLab) => {
            parse_spot(provider, origin).is_ok_and(|spot| spot.org.eq_ignore_ascii_case(&place.org))
        }
        Provider::Jira => false,
    }
}

/// True if this is a repository of the same Azure DevOps organization.
pub fn is_origin_of_org(origin: &str, org: &str) -> bool {
    parse_remote(origin).is_some_and(|remote| remote.org.eq_ignore_ascii_case(org))
}
