//! What the accounts screen says about each service.

use xtstack_core::accounts::account_book::{Access, Finding};
use xtstack_core::connectors::provider::{Provider, host_and_path, org_name};

/// What the app reads on a service: its items, its code and its builds.
pub(crate) fn parts(provider: Provider) -> &'static [&'static str] {
    match provider {
        Provider::AzureDevOps => &["Work Items", "Code", "Build"],
        Provider::GitHub => &["Issues", "Pull requests", "Checks"],
        Provider::GitLab => &["Issues", "Merge requests", "Pipelines"],
        Provider::Jira => &["Issues"],
    }
}

pub(crate) fn results(provider: Provider, access: &Access) -> impl Iterator<Item = (&'static str, &Finding)> {
    parts(provider).iter().copied().zip([&access.work, &access.code, &access.build])
}

/// `Organization`, `Repository` or `Project`.
pub(crate) fn space(provider: Provider) -> &'static str {
    match provider {
        Provider::AzureDevOps => "Organization",
        Provider::GitHub => "Repository",
        Provider::GitLab | Provider::Jira => "Project",
    }
}

/// Where the token goes: the service, or its host when each company has its own.
pub(crate) fn site(org: &str) -> &str {
    match Provider::of(org) {
        provider @ (Provider::AzureDevOps | Provider::GitHub) => provider.name(),
        Provider::GitLab | Provider::Jira => host_and_path(org).0,
    }
}

pub(crate) struct AddressWords {
    pub(crate) label: &'static str,
    pub(crate) example: &'static str,
    pub(crate) note: &'static str,
    pub(crate) missing: &'static str,
}

pub(crate) fn address(provider: Provider) -> AddressWords {
    match provider {
        Provider::AzureDevOps => AddressWords {
            label: "Organization or URL",
            example: "contoso, or https://dev.azure.com/contoso/Project",
            note: "Paste any Azure DevOps address. The app takes the organization and the project from it.",
            missing: "Enter the organization name or its URL.",
        },
        Provider::GitHub => AddressWords {
            label: "Repository or URL",
            example: "owner/repository, or https://github.com/owner/repository",
            note: "Paste any address of the repository. The app takes the owner and the name from it.",
            missing: "Enter the repository or its URL.",
        },
        Provider::GitLab => AddressWords {
            label: "Project URL",
            example: "gitlab.com/group/project",
            note: "Paste any address of the project. The project can be on your own GitLab server.",
            missing: "Enter the URL of the project.",
        },
        Provider::Jira => AddressWords {
            label: "Site and project key",
            example: "example.atlassian.net/KEY",
            note: "Paste any address of the project or of an issue. The app takes the site and the key from it.",
            missing: "Enter the site and the project key.",
        },
    }
}

/// How to make a token, and what to know about it.
pub(crate) fn token_steps(org: &str) -> (String, &'static str) {
    let name = org_name(org);
    match Provider::of(org) {
        Provider::AzureDevOps => (
            format!("Create a PAT for the organization {org} only. Do not select \"All accessible organizations\"."),
            "A PAT for work items only does not need Code and Build. A PAT for reviews only can have Work Items (read).",
        ),
        Provider::GitHub => {
            let (owner, repo) = name.split_once('/').unwrap_or((name, name));
            (
                format!(
                    "Create a fine-grained token. Select {owner} as the resource owner, and give it access to {repo} and to your other repositories of {owner}."
                ),
                "A fine-grained token works for one owner, and the app keeps one token for each GitHub account. For repositories of several owners, use a classic token with the scope repo.",
            )
        }
        Provider::GitLab => (
            format!("Create a personal access token on {}. One token serves all your projects there.", host_and_path(org).0),
            "The role of your account in a project limits what the token can do.",
        ),
        Provider::Jira => (
            format!("Create an API token of the Atlassian account that signs in to {}.", host_and_path(org).0),
            "Use Create API token. A token with scopes does not work with the address of the site.",
        ),
    }
}

/// `one`, `one and two`, or `one, two and three`.
pub(crate) fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}
