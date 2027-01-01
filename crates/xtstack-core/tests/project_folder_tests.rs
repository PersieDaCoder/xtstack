use xtstack_core::runs::project_folder::{is_origin, is_origin_of_org, origin_in};
use xtstack_core::runs::run_model::RunPlace;

fn place(org: &str, project: &str, repo: Option<&str>) -> RunPlace {
    RunPlace { org: org.into(), project: project.into(), repo: repo.map(str::to_owned), ..RunPlace::default() }
}

fn config(url: &str) -> String {
    format!(
        "[core]\n\tbare = false\n[remote \"fork\"]\n\turl = https://github.com/me/x\n[remote \"origin\"]\n\tfetch = +refs\n\tURL = {url}\n"
    )
}

#[test]
fn an_address_loses_its_sign_in_and_its_port() {
    for (url, want) in [
        ("https://user:s3cret@github.com/octo/page.git", "https://github.com/octo/page.git"),
        ("https://s3cret@dev.azure.com/contoso/Alpha/_git/web", "https://dev.azure.com/contoso/Alpha/_git/web"),
        ("ssh://git:s3cret@git.example.com:2222/group/page.git", "ssh://git@git.example.com/group/page.git"),
        ("git@github.com:octo/page.git", "git@github.com:octo/page.git"),
    ] {
        assert_eq!(origin_in(&config(url)).as_deref(), Some(want));
    }
    assert_eq!(origin_in("[remote \"fork\"]\n\turl = https://github.com/me/x\n"), None);
}

#[test]
fn a_clone_belongs_to_the_project_of_its_origin() {
    let github = place("github:Octo/page", "page", None);
    let gitlab = place("gitlab:git.example.com/group/sub/page", "page", None);
    let azure = place("contoso", "Alpha B", None);
    for (origin, place, want) in [
        ("https://github.com/octo/page.git", &github, true),
        ("git@github.com:octo/page.git", &github, true),
        ("ssh://git@github.com/octo/page", &github, true),
        ("https://github.com/octo/page-two", &github, false),
        ("https://gitlab.com/octo/page", &github, false),
        ("ssh://git@git.example.com/group/sub/page.git", &gitlab, true),
        ("https://git.example.com/group/page", &gitlab, false),
        ("https://dev.azure.com/contoso/Alpha%20B/_git/web", &azure, true),
        ("git@ssh.dev.azure.com:v3/Contoso/Alpha%20B/web", &azure, true),
        ("https://dev.azure.com/contoso/Beta/_git/web", &azure, false),
        ("https://github.com/contoso/alpha", &azure, false),
        ("https://example.atlassian.net/KEY", &place("jira:example.atlassian.net/KEY", "KEY", None), false),
    ] {
        assert_eq!(is_origin(origin, place), want, "{origin} {place:?}");
    }
    assert!(!is_origin("https://dev.azure.com/contoso/Alpha%20B/_git/web", &place("contoso", "Alpha B", Some("api"))));
    assert!(is_origin_of_org("https://dev.azure.com/contoso/Beta/_git/web", "CONTOSO"));
}
