use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

use xtstack_core::shell::gui_protocol::{Act, Ask, Reply, Sorted, View};
use xtstack_platform::channel::{self, Address};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_xtstack")
}

fn temp(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "xtstack-cli-{}-{name}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn run(root: &PathBuf, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(bin())
        .args(args)
        .env("HOME", root)
        .env("RUNE_DIRS_ROOT", root)
        .env_remove("XTSTACK_PAT")
        .env_remove("XTSTACK_ORG")
        .env_remove("XTSTACK_PROJECT")
        .env_remove("XTSTACK_ACCOUNT")
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn paths_reports_the_shared_folders_as_json() {
    let root = temp("paths");
    let (code, stdout, stderr) = run(&root, &["paths", "--json"]);
    assert_eq!(code, 0, "{stderr}");
    let value: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(value["ok"], true);
    assert!(value["data"]["config"].as_str().unwrap().contains("config"));
}

#[test]
fn auth_list_is_empty_before_login() {
    let root = temp("list");
    let (code, stdout, stderr) = run(&root, &["auth", "list", "--json"]);
    assert_eq!(code, 0, "{stderr}");
    let value: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(value["ok"], true);
    assert!(value["data"]["holders"].as_array().unwrap().is_empty());
}

#[test]
fn config_emails_round_trip() {
    let root = temp("config");
    let (code, _, stderr) = run(&root, &["config", "set-email", "alice@example.com", "a@example.com", "--json"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(&root, &["config", "show", "--json"]);
    assert_eq!(code, 0, "{stderr}");
    let value: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(value["data"]["emails"][0][0], "alice@example.com");
    assert_eq!(value["data"]["emails"][0][1], "a@example.com");
}

#[test]
fn login_without_org_fails_with_json_error() {
    let root = temp("login");
    let (code, stdout, stderr) = run(&root, &["auth", "login", "--json"]);
    assert_ne!(code, 0);
    assert!(stdout.is_empty());
    let value: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(value["ok"], false);
    assert!(value["error"]["message"].as_str().unwrap().contains("--org"));
}

#[test]
fn local_commands_never_need_a_pat() {
    let root = temp("local");
    for args in [["log", "--json"].as_slice(), ["home", "--help"].as_slice(), ["api", "--help"].as_slice()] {
        let (code, _, stderr) = run(&root, args);
        assert_eq!(code, 0, "{args:?}: {stderr}");
    }
}

#[test]
fn completions_are_generated() {
    let root = temp("comp");
    let (code, stdout, stderr) = run(&root, &["completions", "bash"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("_xtstack"));
}

#[test]
fn pr_create_reads_the_branch_and_the_remote_from_git() {
    let root = temp("pr-git");
    for args in [
        ["init", "-q"].as_slice(),
        ["symbolic-ref", "HEAD", "refs/heads/fix/25107-venue-check"].as_slice(),
        ["remote", "add", "origin", "https://dev.azure.com/contoso/Alpha%20B/_git/web"].as_slice(),
    ] {
        assert!(Command::new("git").args(args).current_dir(&root).status().unwrap().success(), "{args:?}");
    }
    let output = Command::new(bin())
        .args(["pr", "create", "--target", "develop", "--dry-run"])
        .current_dir(&root)
        .env("HOME", &root)
        .env("RUNE_DIRS_ROOT", &root)
        .env_remove("XTSTACK_PAT")
        .env_remove("XTSTACK_ORG")
        .env_remove("XTSTACK_PROJECT")
        .env_remove("XTSTACK_ACCOUNT")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("contoso/Alpha B"), "{stderr}");
}

#[test]
fn pr_list_help_lists_the_query_filters() {
    let root = temp("pr-help");
    let (code, stdout, stderr) = run(&root, &["pr", "list", "--help"]);
    assert_eq!(code, 0, "{stderr}");
    for flag in ["--repo", "--creator", "--contributor", "--main-contributor", "--reviewer", "--status", "--all", "--search", "--top"] {
        assert!(stdout.contains(flag), "pr list help misses {flag}: {stdout}");
    }
    assert!(stdout.contains("merge-conflicts") && stdout.contains("abandoned"), "{stdout}");
}

#[test]
fn pr_list_rejects_unknown_statuses_before_reading_credentials() {
    let root = temp("pr-status");
    let (code, stdout, stderr) = run(&root, &["pr", "list", "--status", "bogus", "--json"]);
    assert_ne!(code, 0);
    let message = format!("{stdout}{stderr}");
    assert!(message.contains("unknown pull request status") && message.contains("merge-conflicts"), "{message}");
}

#[test]
fn item_list_help_lists_the_repeatable_filters() {
    let root = temp("item-help");
    let (code, stdout, stderr) = run(&root, &["item", "list", "--help"]);
    assert_eq!(code, 0, "{stderr}");
    for flag in ["--state", "--type", "--assignee", "--iteration", "--tags", "--open", "--all", "--query", "--search", "--top", "--mine"] {
        assert!(stdout.contains(flag), "item list help misses {flag}: {stdout}");
    }
    assert_eq!(stdout.matches("repeatable or comma-separated").count(), 5, "{stdout}");
    for phrase in ["any state matches", "any type matches", "any assignee matches", "short names or full paths", "any of these tags"] {
        assert!(stdout.contains(phrase), "item list help misses {phrase:?}: {stdout}");
    }
    assert!(
        stdout.contains("Filters combine with AND; repeated or comma-separated values of the same filter combine with OR."),
        "{stdout}"
    );
    assert!(stdout.contains("--state Active --state Resolved"), "{stdout}");
    assert!(stdout.contains("--assignee alice@example.com,bob@example.com"), "{stdout}");
}

#[test]
fn item_list_accepts_repeated_and_comma_separated_filters() {
    let root = temp("item-repeat");
    let (code, stdout, stderr) = run(
        &root,
        &[
            "item",
            "list",
            "--state",
            "Active",
            "--state",
            "Resolved,Closed",
            "--type",
            "Task",
            "--type",
            "Bug",
            "--assignee",
            "Alice",
            "--assignee",
            "Bob",
            "--iteration",
            "Sprint 1",
            "--iteration",
            "Sprint 2",
            "--tags",
            "backend",
            "--tags",
            "api",
            "--org",
            "contoso",
            "--project",
            "Alpha",
            "--json",
        ],
    );
    assert_ne!(code, 0);
    let message = format!("{stdout}{stderr}");
    assert!(
        message.contains("no account has a PAT for contoso/Alpha"),
        "every repeated/comma filter value should parse, then fail on credentials: {message}"
    );
}

/// A data folder with a short path: a Unix socket path has about 100 characters at most.
fn gui_data(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("xtg-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// Runs `xtstack gui` against an app that always gives this reply. Returns what the app was asked.
fn gui(name: &str, reply: Reply, args: &[&str]) -> ((i32, String, String), Vec<Ask>) {
    let data = gui_data(name);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let heard = asked.clone();
    let answer = move |line: &str| {
        heard.lock().unwrap().push(serde_json::from_str(line).unwrap());
        serde_json::to_string(&reply).unwrap()
    };
    channel::serve(&Address::new(&data, args.contains(&"--demo")), Arc::new(answer)).unwrap();
    let mut all = vec!["--data-dir", data.to_str().unwrap(), "gui"];
    all.extend(args);
    let done = run(&data, &all);
    let asked = asked.lock().unwrap().clone();
    (done, asked)
}

#[test]
fn gui_sends_the_act_and_prints_the_new_state() {
    let view = View { screen: "work".into(), count: 3, sort: Some(Sorted { column: "changed".into(), desc: true }), ..View::default() };
    let ((code, stdout, stderr), asked) = gui("sort", Reply::Ok(Box::new(view)), &["sort", "changed", "--desc", "--json"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(asked, [Ask { act: Act::Sort { column: "changed".into(), down: true }, wait: true, focus: false }]);
    let value: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        (value["ok"].as_bool(), value["data"]["screen"].as_str(), value["data"]["count"].as_u64()),
        (Some(true), Some("work"), Some(3))
    );

    let ((code, _, stderr), asked) =
        gui("filter", Reply::Ok(Box::default()), &["filter", "state=Active", "assignee=Mai Tran", "--focus", "--no-wait", "--demo"]);
    assert_eq!(code, 0, "{stderr}");
    let pairs = vec![("state".to_owned(), "Active".to_owned()), ("assignee".to_owned(), "Mai Tran".to_owned())];
    assert_eq!(asked, [Ask { act: Act::Filter(pairs), wait: false, focus: true }]);
}

#[test]
fn gui_fails_when_the_app_refuses() {
    let ((code, stdout, stderr), _) = gui("off", Reply::Error("Agents cannot move this window.".into()), &["show", "home", "--json"]);
    assert_ne!(code, 0);
    assert!(stdout.is_empty());
    let value: serde_json::Value = serde_json::from_str(&stderr).unwrap();
    assert_eq!(value["error"]["message"], "Agents cannot move this window.");
}

#[test]
fn gui_says_that_the_app_is_not_running() {
    let data = gui_data("none");
    let folder = data.to_str().unwrap();
    let (code, _, stderr) = run(&data, &["--data-dir", folder, "gui", "state"]);
    assert_ne!(code, 0);
    assert!(stderr.contains("not running") && stderr.contains("--launch"), "{stderr}");
    let (code, _, stderr) = run(&data, &["--data-dir", folder, "gui", "filter", "active"]);
    assert_ne!(code, 0);
    assert!(stderr.contains("facet=value"), "{stderr}");
}
