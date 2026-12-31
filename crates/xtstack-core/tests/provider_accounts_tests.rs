//! Accounts of GitHub, GitLab and Jira, and proof that the accounts of Azure DevOps stay as they were.

mod support;

use std::sync::Arc;

use support::{Fake, FakeVault, Folder};
use xtstack_core::accounts::account_book::{Access, Book, Finding, load_book, same_account, save_book};
use xtstack_core::accounts::account_desk::{Desk, Done, Order, vault_name};
use xtstack_core::accounts::check_access::Verdict;
use xtstack_core::accounts::credentials::Secret;
use xtstack_core::connectors::provider::{Provider, guess, parse_any, parse_page, parse_spot, token_scopes};
use xtstack_core::work_items::search_items::{Link, Remote, parse_link, parse_remote};

/// A book as version 0.1.7 wrote it, before there were other services.
const OLD_BOOK: &str = r#"{
  "imported": true,
  "accounts": [
    {
      "org": "contoso", "account": "Work@example.com", "name": "Work", "expires": "2027-03-01",
      "enabled": true, "checked": "2026-12-01T09:00", "listing": {"reach": "reads", "note": ""},
      "access": [{"project": "Alpha", "work": {"reach": "reads", "note": ""}, "code": {"reach": "no access", "note": "x"},
        "build": {"reach": "not tested", "note": ""}}]
    }
  ],
  "projects": [{"org": "contoso", "project": "Alpha", "work": "Work@example.com", "code": null, "confirmed": true}]
}"#;

struct Room {
    folder: Folder,
    vault: Arc<FakeVault>,
    desk: Desk,
}

fn room() -> Room {
    let (folder, vault) = (Folder::new(), Arc::new(FakeVault::default()));
    let desk = Desk::new(Arc::new(Fake::default()), vault.clone(), &folder.0, None, || "2026-12-31T09:00".into());
    Room { folder, vault, desk }
}

fn verdict(org: &str, account: &str) -> Verdict {
    let project = parse_any(org).unwrap().project;
    let access = Access { project: project.clone(), work: Finding::reads(), code: Finding::reads(), build: Finding::reads() };
    Verdict { org: org.into(), account: account.into(), projects: vec![project], access: vec![access], ..Verdict::default() }
}

impl Room {
    fn change(&self, order: Order) -> Book {
        match self.desk.run(order).unwrap() {
            Done::Book { book, .. } => book,
            other => panic!("{other:?}"),
        }
    }

    fn add(&self, org: &str, account: &str, token: Option<&str>, expires: Option<&str>) -> Book {
        let mut book = self.change(Order::Load);
        let verdict = verdict(org, account);
        let holder = book.holder_after(&verdict, expires.map(str::to_owned), "2026-12-31T09:00");
        book.put(holder.clone(), Vec::new());
        let places = vec![book.suggest(org, &verdict.projects[0])];
        self.change(Order::Save { holder, places, token: token.map(|t| Secret::new(t.into())) })
    }
}

#[test]
fn an_old_book_loads_and_saves_without_a_change() {
    let room = room();
    let (file, copy) = (room.folder.0.join("accounts.json"), room.folder.0.join("copy.json"));
    std::fs::write(&file, OLD_BOOK).unwrap();
    let book = load_book(&file).unwrap();
    let holder = book.holder("contoso", "work@example.com").unwrap();
    assert_eq!((holder.projects(), holder.expires.as_deref(), book.imported), (vec!["Alpha".to_owned()], Some("2027-03-01"), true));
    save_book(&copy, &book).unwrap();
    assert_eq!(load_book(&copy).unwrap(), book);
    let text = |path| serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(path).unwrap()).unwrap();
    let (old, new) = (text(&file), text(&copy));
    assert_eq!(old, new);
    assert_eq!(vault_name("Contoso", "Work@Example.com"), "contoso/work@example.com", "a saved PAT is found under its old name");
    room.vault.kept.lock().unwrap().insert("contoso/work@example.com".into(), Secret::new("sekret".into()));
    let found = room.desk.connections().unwrap();
    assert_eq!((found.connections.len(), found.problems.len()), (1, 0));
}

#[test]
fn any_address_names_its_service() {
    for (typed, org, project) in [
        ("contoso", "contoso", ""),
        ("contoso/Alpha", "contoso", "Alpha"),
        ("https://dev.azure.com/contoso/Alpha", "contoso", "Alpha"),
        ("github:octo/web", "github:octo/web", "web"),
        ("https://github.com/octo/web/pull/7", "github:octo/web", "web"),
        ("git@github.com:octo/web.git", "github:octo/web", "web"),
        ("github.com/octo/gitlab-runner", "github:octo/gitlab-runner", "gitlab-runner"),
        ("gitlab:gitlab.com/group/sub/web", "gitlab:gitlab.com/group/sub/web", "web"),
        ("https://gitlab.example.com/group/web/-/issues", "gitlab:gitlab.example.com/group/web", "web"),
        ("gitlab:code.example.com/group/web", "gitlab:code.example.com/group/web", "web"),
        ("jira:example.atlassian.net/key", "jira:example.atlassian.net/KEY", "KEY"),
        ("https://example.atlassian.net/browse/KEY-12", "jira:example.atlassian.net/KEY", "KEY"),
    ] {
        let spot = parse_any(typed).unwrap_or_else(|e| panic!("{typed}: {e}"));
        assert_eq!((spot.org.as_str(), spot.project.as_str()), (org, project), "{typed}");
        if Provider::of(org) != Provider::AzureDevOps {
            assert_eq!(parse_spot(Provider::of(org), org).unwrap(), spot, "the saved name reads back: {org}");
        }
    }
    assert!(parse_any("https://example.com/octo/web").unwrap_err().contains("github:owner/repo"));
    assert!(parse_any("github:octo").is_err() && parse_any("jira:example.atlassian.net").is_err());
}

#[test]
fn only_the_host_says_the_service() {
    for (typed, wanted) in [
        ("owner/gitlab-runner", None),
        ("contoso/github.com", None),
        ("notgithub.com/a/b", None),
        ("git@gitlab.example.com:group/web.git", Some(Provider::GitLab)),
        ("https://user:pass@github.com/octo/web", Some(Provider::GitHub)),
        ("contoso.visualstudio.com", Some(Provider::AzureDevOps)),
        ("example.atlassian.net/KEY", Some(Provider::Jira)),
    ] {
        assert_eq!(guess(typed), wanted, "{typed}");
    }
    for provider in Provider::ALL {
        assert!(!token_scopes(provider).is_empty(), "{provider:?}");
    }
}

#[test]
fn a_second_repository_uses_the_same_token() {
    let room = room();
    room.add("github:octo/web", "Octo", Some("sekret"), Some("2027-02-01"));
    let book = room.change(Order::Load);
    assert_eq!(book.accounts_for("github:octo/api"), ["Octo"]);
    assert!(book.accounts_for("contoso").is_empty() && book.accounts_for("gitlab:gitlab.com/octo/api").is_empty());
    assert_eq!(book.token_expiry("github:octo/api", "octo").as_deref(), Some("2027-02-01"));

    let expiry = book.token_expiry("github:octo/api", "octo");
    let book = room.add("github:octo/api", "octo", None, expiry.as_deref());
    assert_eq!(room.vault.names(), ["github:github.com/octo"]);
    assert_eq!(book.sharers("github:octo/web", "octo").iter().map(|h| h.org.as_str()).collect::<Vec<_>>(), ["github:octo/api"]);
    let found = room.desk.connections().unwrap();
    assert_eq!((found.connections.len(), found.problems.len()), (2, 0));

    // A new token replaces it for each repository, with its date.
    let book = room.add("github:octo/api", "octo", Some("sekret-new"), Some("2027-09-01"));
    assert!(book.holders.iter().all(|h| h.expires.as_deref() == Some("2027-09-01")), "{:?}", book.holders);
    assert!(room.vault.holds("github:github.com/octo", "sekret-new"));
}

#[test]
fn the_token_goes_with_the_last_place_that_uses_it() {
    let room = room();
    for org in ["github:octo/web", "github:octo/api", "github:octo/docs"] {
        room.add(org, "octo", Some("sekret"), None);
    }
    room.add("contoso", "octo", Some("other"), None);
    let remove = |org: &str| Order::Remove { org: org.into(), account: "octo".into() };
    let book = room.change(remove("github:octo/web"));
    assert_eq!((book.holders.len(), book.places.iter().filter(|p| p.org.contains("web")).count()), (3, 0));
    assert_eq!(room.vault.names(), ["contoso/octo", "github:github.com/octo"]);

    let book = room.change(Order::DropProject { org: "github:octo/api".into(), project: "api".into() });
    assert!(book.holder("github:octo/api", "octo").is_none(), "a repository is a whole place, so its account goes too");
    assert_eq!(room.vault.names().len(), 2, "docs still needs the token");
    room.change(Order::DropProject { org: "github:octo/docs".into(), project: "docs".into() });
    assert_eq!(room.vault.names(), ["contoso/octo"]);
}

#[test]
fn messages_name_the_service_and_its_token() {
    let error = same_account(&verdict("github:octo/web", "octo"), Some("mona")).unwrap_err();
    assert!(error.cause.starts_with("This token belongs to octo") && error.fix.contains("Sign in to GitHub"), "{error:?}");
    let error = same_account(&verdict("contoso", "a@example.com"), Some("b@example.com")).unwrap_err();
    assert!(error.cause.starts_with("This PAT belongs to") && error.fix.contains("Sign in to Azure DevOps"), "{error:?}");
    let room = room();
    let order = Order::Verify { org: "github:octo/web".into(), projects: Vec::new(), token: None, expect: Some("octo".into()) };
    let error = room.desk.run(order).unwrap_err();
    assert!(error.cause.contains("has no token for octo on octo/web") && error.fix == "Replace the token.", "{error:?}");
}

#[test]
fn links_and_remotes_of_other_services_are_understood() {
    let item = |org: &str, id| Some(Link::Item { org: org.into(), id });
    let pr = |org: &str, id| Some(Link::Pr { org: org.into(), id });
    for (typed, wanted) in [
        ("https://github.com/octo/web/issues/12#note", item("github:octo/web", 12)),
        ("https://github.com/octo/issues/issues/12", item("github:octo/issues", 12)),
        ("https://github.com/octo/web/pull/9/files", pr("github:octo/web", 9)),
        ("https://gitlab.com/group/sub/web/-/merge_requests/3", pr("gitlab:gitlab.com/group/sub/web", 3)),
        ("https://example.atlassian.net/browse/KEY-12", item("jira:example.atlassian.net/KEY", 12)),
        ("https://github.com/octo/web", None),
    ] {
        assert_eq!(parse_link(typed), wanted, "{typed}");
    }
    assert_eq!(parse_page("https://github.com/octo/pull/pull/4"), Some(("github:octo/pull".into(), 4, true)));
    let at = |org: &str, repo: &str| Some(Remote { org: org.into(), project: repo.into(), repo: repo.into() });
    assert_eq!(parse_remote("git@github.com:octo/web.git"), at("github:octo/web", "web"));
    assert_eq!(parse_remote("https://gitlab.example.com/group/web.git"), at("gitlab:gitlab.example.com/group/web", "web"));
    assert_eq!(parse_remote("https://example.com/octo/web.git"), None);
}
