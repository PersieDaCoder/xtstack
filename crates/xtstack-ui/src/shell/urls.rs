use xtstack_core::model::{PullRequest, WorkItem};

pub fn parse_target(query: &str) -> Option<(Option<String>, u32)> {
    if let Ok(id) = query.trim_start_matches('#').parse() {
        return Some((None, id));
    }
    let rest = query.strip_prefix("https://dev.azure.com/")?;
    let mut parts = rest.split(['/', '?', '#']);
    let org = parts.next()?.to_owned();
    let mut parts = parts.skip_while(|p| *p != "_workitems").skip(1);
    let id = parts.find_map(|p| p.parse().ok())?;
    Some((Some(org), id))
}

pub(crate) fn encode(part: &str) -> String {
    part.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

pub fn item_url(item: &WorkItem) -> String {
    format!("https://dev.azure.com/{}/{}/_workitems/edit/{}", encode(&item.org), encode(&item.project), item.id)
}

pub fn repo_url(org: &str, project: &str, repo: &str, rest: &str) -> String {
    format!("https://dev.azure.com/{}/{}/_git/{}/{rest}", encode(org), encode(project), encode(repo))
}

pub fn pr_url(pr: &PullRequest) -> String {
    format!("https://dev.azure.com/{}/{}/_git/{}/pullrequest/{}", encode(&pr.org), encode(&pr.project), encode(&pr.repo), pr.id)
}
