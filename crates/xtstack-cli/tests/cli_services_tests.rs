//! The command line with GitHub, GitLab and Jira. Nothing here signs in or reads a credential store.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn home(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("xtstack-services-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn run(root: &Path, args: &[&str]) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtstack"));
    command.args(args).current_dir(root).stdin(Stdio::null()).env("HOME", root).env("RUNE_DIRS_ROOT", root);
    for name in ["XTSTACK_PAT", "XTSTACK_ORG", "XTSTACK_PROJECT", "XTSTACK_ACCOUNT"] {
        command.env_remove(name);
    }
    let done = command.output().unwrap();
    (done.status.success(), format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)))
}

/// Two repositories with one GitHub token. The accounts are off, so no command reads the credential store.
fn with_book(name: &str) -> (PathBuf, String) {
    let root = home(name);
    let holder = |org: &str| {
        let read = serde_json::json!({"reach": "reads", "note": ""});
        let project = org.rsplit('/').next().unwrap();
        serde_json::json!({
            "org": org, "account": "octo", "name": "Octo", "expires": null, "enabled": false, "checked": "", "listing": read,
            "access": [{"project": project, "work": read, "code": read, "build": read}],
        })
    };
    let book = serde_json::json!({"accounts": [holder("github:octo/api"), holder("github:octo/web")], "projects": [], "imported": false});
    let config = root.join("config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("accounts.json"), book.to_string()).unwrap();
    let config = config.to_str().unwrap().to_owned();
    (root, config)
}

#[test]
fn items_and_pull_requests_accept_each_way_to_name_a_project() {
    let root = home("forms");
    for (org, wanted) in [
        ("github:octo/web", "github:octo/web"),
        ("https://github.com/octo/web/issues", "github:octo/web"),
        ("gitlab:gitlab.example.com/group/web", "gitlab:gitlab.example.com/group/web"),
        ("https://gitlab.com/group/sub/web/-/issues", "gitlab:gitlab.com/group/sub/web"),
        ("jira:example.atlassian.net/key", "jira:example.atlassian.net/KEY"),
        ("https://example.atlassian.net/browse/KEY-3", "jira:example.atlassian.net/KEY"),
    ] {
        for command in [["item", "list"], ["sprint", "list"], ["pr", "repos"]] {
            let (ok, text) = run(&root, &[command[0], command[1], "--org", org]);
            assert!(!ok && text.contains(&format!("no account has a token for {wanted}")), "{org} {command:?}: {text}");
        }
    }
    let (_, text) = run(&root, &["item", "list", "--org", "contoso", "--project", "Alpha"]);
    assert!(text.contains("no account has a PAT for contoso/Alpha"), "{text}");
}

#[test]
fn a_wrong_address_says_what_to_type() {
    let root = home("wrong");
    let (ok, text) = run(&root, &["item", "list", "--org", "github:octo"]);
    assert!(!ok && text.contains("--org: Use owner/repository"), "{text}");
    let (ok, text) = run(&root, &["item", "list", "--org", "https://example.com/octo/web"]);
    assert!(!ok && text.contains("github:owner/repo"), "{text}");
    for command in ["item", "pr"] {
        let (ok, text) = run(&root, &[command, "show", "words"]);
        assert!(!ok && text.contains("is not a") && !text.contains("Azure DevOps"), "{text}");
    }
}

#[test]
fn commands_for_azure_devops_say_so() {
    let root = home("azure");
    for args in [
        ["api", "GET", "/_apis/projects"].as_slice(),
        ["query", "list"].as_slice(),
        ["item", "list", "--query", "SELECT [System.Id] FROM WorkItems"].as_slice(),
        ["backlog", "list"].as_slice(),
        ["project", "list"].as_slice(),
        ["user", "list"].as_slice(),
        ["repo", "list"].as_slice(),
        ["search", "work", "--words", "words"].as_slice(),
    ] {
        let mut all = args.to_vec();
        all.extend(["--org", "github:octo/web"]);
        let (ok, text) = run(&root, &all);
        assert!(!ok && text.contains("works with Azure DevOps only, and octo/web is on GitHub"), "{args:?}: {text}");
    }
}

#[test]
fn login_asks_for_what_the_service_needs() {
    let root = home("login");
    let (ok, text) = run(&root, &["auth", "login", "--org", "jira:example.atlassian.net/KEY", "--pat-stdin"]);
    assert!(!ok && text.contains("pass --account with the email"), "{text}");
    let (ok, text) = run(&root, &["auth", "login", "--org", "github:octo/web", "--projects", "api", "--pat-stdin"]);
    assert!(!ok && text.contains("auth add-project") && text.contains("each repository"), "{text}");
    let (ok, text) = run(&root, &["auth", "login", "--org", "github:octo/web", "--pat-stdin"]);
    assert!(!ok && text.contains("the token from standard input is empty"), "{text}");
    let (ok, text) = run(&root, &["auth", "login", "--org", "contoso", "--pat-stdin"]);
    assert!(!ok && text.contains("the PAT from standard input is empty"), "{text}");
}

#[test]
fn remove_says_that_a_shared_token_stays() {
    let (root, config) = with_book("remove");
    let args = ["auth", "remove", "--account", "octo", "--dry-run", "--config-dir", &config, "--org"];
    let (ok, text) = run(&root, &[args.as_slice(), &["https://github.com/octo/web"]].concat());
    assert!(ok && text.contains("Remove octo on github:octo/web but keep its token, because github:octo/api also uses it."), "{text}");

    // Removing it needs no credential store, because the token stays.
    let (ok, text) = run(&root, &["auth", "drop-project", "--org", "github:octo/web", "--yes", "--config-dir", &config]);
    assert!(ok && !text.contains("octo/web"), "{text}");
    let (ok, text) = run(&root, &["auth", "remove", "--account", "octo", "--dry-run", "--config-dir", &config, "--org", "github:octo/api"]);
    assert!(ok && text.contains("Remove octo on github:octo/api and delete its stored token."), "{text}");
}

#[test]
fn a_pull_request_can_start_in_a_github_folder() {
    let root = home("git");
    for args in [
        ["init", "-q"].as_slice(),
        ["symbolic-ref", "HEAD", "refs/heads/fix/12-door"].as_slice(),
        ["remote", "add", "origin", "https://someone:sekret@github.com/octo/web.git"].as_slice(),
    ] {
        assert!(Command::new("git").args(args).current_dir(&root).status().unwrap().success(), "{args:?}");
    }
    let (ok, text) = run(&root, &["pr", "create", "--target", "main", "--dry-run"]);
    assert!(!ok && text.contains("--org github:octo/web") && !text.contains("sekret"), "{text}");
}
