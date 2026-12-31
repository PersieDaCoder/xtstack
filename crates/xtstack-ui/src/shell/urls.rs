use xtstack_core::connectors::provider::{Provider, item_name, item_page, org_name, parse_page, place_name, pull_page, repo_page};
use xtstack_core::model::{PullRequest, WorkItem};
use xtstack_core::work_items::search_items::{Link, parse_link};

/// An ID or the page of an item. The text is in small letters.
pub fn parse_target(query: &str) -> Option<(Option<String>, u32)> {
    if let Ok(id) = query.trim_start_matches('#').parse() {
        return Some((None, id));
    }
    if let Some((org, id, false)) = parse_page(query) {
        return Some((Some(org), id));
    }
    let rest = query.strip_prefix("https://dev.azure.com/")?;
    let mut parts = rest.split(['/', '?', '#']);
    let org = parts.next()?.to_owned();
    let mut parts = parts.skip_while(|p| *p != "_workitems").skip(1);
    let id = parts.find_map(|p| p.parse().ok())?;
    Some((Some(org), id))
}

/// An ID or a page of any service.
pub(crate) fn any_link(typed: &str) -> Option<Link> {
    parse_link(typed).or_else(|| parse_page(typed).map(|(org, id, pr)| if pr { Link::Pr { org, id } } else { Link::Item { org, id } }))
}

pub(crate) fn encode(part: &str) -> String {
    part.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

pub fn item_url(item: &WorkItem) -> String {
    item_page(&item.org, &item.project, item.id)
}

pub fn repo_url(org: &str, project: &str, repo: &str, rest: &str) -> String {
    repo_page(org, project, repo, rest)
}

pub fn pr_url(pr: &PullRequest) -> String {
    pull_page(&pr.org, &pr.project, &pr.repo, pr.id)
}

/// An item with its place: `contoso 12`, `owner/repo 12` or `KEY-12`.
pub(crate) fn item_tag(org: &str, id: u32) -> String {
    match Provider::of(org) {
        Provider::Jira => item_name(org, id),
        _ => format!("{} {id}", org_name(org)),
    }
}

/// The repository of a pull request: `contoso / web` or `owner/repo`.
pub(crate) fn repo_name(org: &str, repo: &str) -> String {
    place_name(org, repo)
}
