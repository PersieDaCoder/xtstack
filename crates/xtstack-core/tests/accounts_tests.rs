mod support;

use std::sync::Arc;

use serde_json::json;
use support::{Fake, FakeVault, Folder, identity, json as ok, status};
use xtstack_core::accounts::account_book::{Address, Book, Finding, Reach, load_book, parse_address, save_book, token_page};
use xtstack_core::accounts::account_desk::{Desk, Done, Order, vault_name};
use xtstack_core::accounts::check_access::Verdict;
use xtstack_core::accounts::credentials::{STORE, Secret};
use xtstack_core::ado_http::client::{HttpResponse, Method};
use xtstack_core::data::read_snapshot::load_snapshot_with;

const TOKEN: &str = "sekret-work";
const OLD: &str = r#"{"tenants":{
    "one":{"org":"contoso","project":"Alpha","token":"sekret-work"},
    "two":{"org":"contoso","project":"Beta","token":"sekret-weak"},
    "code":{"org":"contoso","project":"Alpha","token":"sekret-code"},
    "dead":{"org":"fabrikam","project":"Gamma","token":"sekret-dead"}
}}"#;

fn address(org: &str, project: Option<&str>) -> Address {
    Address { org: org.into(), project: project.map(str::to_owned) }
}

fn names(names: &[&str]) -> HttpResponse {
    let list: Vec<_> = names.iter().map(|n| json!({ "name": n })).collect();
    ok(json!({ "value": list }))
}

fn fake() -> Fake {
    let none = || ok(json!({"value": [], "workItems": []}));
    Fake::default()
        .on(Method::Get, "contoso/_apis/connectionData as sekret-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "contoso/_apis/connectionData as sekret-weak", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "contoso/_apis/connectionData as sekret-code", identity("id-code", "code@example.com", "Code"))
        .on(Method::Get, "_apis/connectionData", status(401))
        .on(Method::Get, "_apis/projects as sekret-work", names(&["Beta", "Alpha"]))
        .on(Method::Get, "_apis/projects", status(401))
        .on(Method::Post, "_apis/wit/wiql as sekret-work", none())
        .on(Method::Post, "_apis/wit/wiql", status(401))
        .on(Method::Get, "_apis/git/pullrequests as sekret-code", none())
        .on(Method::Get, "_apis/git/pullrequests", status(401))
        .on(Method::Get, "_apis/build/definitions as sekret-code", none())
        .on(Method::Get, "_apis/build/definitions", status(404))
}

struct Room {
    folder: Folder,
    vault: Arc<FakeVault>,
    web: Arc<Fake>,
    desk: Desk,
}

fn room() -> Room {
    let (folder, vault, web) = (Folder::new(), Arc::new(FakeVault::default()), Arc::new(fake()));
    let desk = Desk::new(web.clone(), vault.clone(), &folder.0.join("app"), Some(folder.0.join("old.json")), || "2026-02-03T09:00".into());
    Room { folder, vault, web, desk }
}

impl Room {
    fn verdict(&self, token: Option<&str>, projects: &[&str], expect: Option<&str>) -> Result<Verdict, String> {
        let order = Order::Verify {
            org: "contoso".into(),
            projects: projects.iter().map(|p| p.to_string()).collect(),
            token: token.map(|t| Secret::new(t.into())),
            expect: expect.map(str::to_owned),
        };
        match self.desk.run(order) {
            Ok(Done::Verdict(verdict)) => Ok(verdict),
            Ok(other) => panic!("{other:?}"),
            Err(trouble) => Err(format!("{} {}", trouble.cause, trouble.fix)),
        }
    }

    fn change(&self, order: Order) -> Book {
        match self.desk.run(order).unwrap() {
            Done::Book { book, .. } => book,
            other => panic!("{other:?}"),
        }
    }

    fn add(&self, token: &str, projects: &[&str]) -> Book {
        let verdict = self.verdict(Some(token), projects, None).unwrap();
        let mut book = self.change(Order::Load);
        let holder = book.holder_after(&verdict, Some("2026-03-01".into()), "2026-02-03T09:00");
        book.put(holder.clone(), Vec::new());
        let places = projects.iter().map(|p| book.suggest("contoso", p)).collect();
        self.change(Order::Save { holder, places, token: Some(Secret::new(token.into())) })
    }

    fn file(&self) -> std::path::PathBuf {
        self.folder.0.join("app/accounts.json")
    }
}

#[test]
fn reads_the_organization_and_project_from_any_address() {
    for (text, want) in [
        ("contoso", address("contoso", None)),
        (" contoso / Alpha ", address("contoso", Some("Alpha"))),
        ("https://dev.azure.com/contoso", address("contoso", None)),
        ("dev.azure.com/contoso/", address("contoso", None)),
        ("https://dev.azure.com/contoso/Alpha%20Project/_workitems/edit/12?x=1", address("contoso", Some("Alpha Project"))),
        ("https://someone@dev.azure.com/contoso/Alpha/_git/web", address("contoso", Some("Alpha"))),
        ("https://dev.azure.com/contoso/_usersSettings/tokens", address("contoso", None)),
        ("https://contoso.visualstudio.com/DefaultCollection/Alpha/_boards", address("contoso", Some("Alpha"))),
    ] {
        assert_eq!(parse_address(text), Ok(want), "{text}");
    }
    let pasted = "a".repeat(52);
    for bad in ["", "https://example.com/contoso", "https://dev.azure.com/", "con toso", "-contoso", pasted.as_str()] {
        assert!(parse_address(bad).is_err(), "{bad}");
    }
    assert!(!parse_address(&pasted).unwrap_err().contains(&pasted));
    assert_eq!(token_page("contoso"), "https://dev.azure.com/contoso/_usersSettings/tokens");
}

#[test]
fn verify_shows_the_account_and_each_scope() {
    let room = room();
    let verdict = room.verdict(Some(TOKEN), &["Alpha"], None).unwrap();
    assert_eq!((verdict.account.as_str(), verdict.display_name.as_str()), ("work@example.com", "Work"));
    assert_eq!(verdict.projects, ["Alpha", "Beta"]);
    let access = &verdict.access[0];
    assert_eq!((access.work.reach, access.code.reach, access.build.reach), (Reach::Reads, Reach::NoAccess, Reach::NotFound));
    assert!(access.code.note.contains("401") && access.code.note.contains("Code (read)") && access.code.note.contains("token page"));
    assert!(access.build.note.contains("404") && access.build.note.contains("hidden"));

    let listless = room.verdict(Some("sekret-code"), &[], None).unwrap();
    assert_eq!((listless.listing.reach, listless.access[0].build.reach), (Reach::NoAccess, Reach::Untested));
    assert!(listless.listing.note.contains("Project and Team (read)"));
    assert!(room.web.seen.lock().unwrap().iter().all(|r| r.url.starts_with("https://dev.azure.com/contoso/")));
    assert!(room.web.seen.lock().unwrap().iter().all(|r| r.method == Method::Get || r.url.contains("/_apis/wit/wiql")));
}

#[test]
fn verify_names_the_cause_and_the_fix() {
    let room = room();
    let error = room.verdict(Some("sekret-dead"), &[], None).unwrap_err();
    assert!(error.contains("401") && error.contains("expired") && error.contains("contoso") && error.contains("token page"), "{error}");
    let page = Fake::default().on(
        Method::Get,
        "connectionData",
        HttpResponse { content_type: "text/html".into(), body: b"<html>".to_vec(), ..status(200) },
    );
    let desk = Desk::new(Arc::new(page), room.vault.clone(), &room.folder.0, None, String::new);
    let order = Order::Verify { org: "contoso".into(), projects: Vec::new(), token: Some(Secret::new(TOKEN.into())), expect: None };
    assert!(desk.run(order).unwrap_err().cause.contains("sign-in page"));
}

#[test]
fn a_pat_of_another_account_is_refused() {
    let room = room();
    room.add(TOKEN, &["Alpha"]);
    let error = room.verdict(Some("sekret-code"), &["Alpha"], Some("work@example.com")).unwrap_err();
    assert!(error.contains("belongs to code@example.com, not to work@example.com"), "{error}");
    assert!(room.vault.holds("contoso/work@example.com", TOKEN));
}

#[test]
fn the_token_is_in_the_vault_only() {
    let room = room();
    let book = room.add(TOKEN, &["Alpha"]);
    room.add("sekret-code", &["Alpha"]);
    assert_eq!(room.vault.names(), ["contoso/code@example.com", "contoso/work@example.com"]);
    let saved = std::fs::read_to_string(room.file()).unwrap();
    assert!(saved.contains("work@example.com") && !saved.contains("sekret"));
    assert_eq!(book.holders[0].expires.as_deref(), Some("2026-03-01"));
    let order = Order::Save { holder: book.holders[0].clone(), places: Vec::new(), token: Some(Secret::new(TOKEN.into())) };
    let found = room.desk.connections().unwrap();
    for text in [format!("{order:?}"), format!("{found:?}"), format!("{book:?}"), format!("{:?}", room.web.seen.lock().unwrap())] {
        assert!(!text.contains("sekret") && !text.contains(&support::basic(TOKEN)));
    }
}

#[test]
fn the_file_keeps_everything_but_the_token() {
    let room = room();
    room.add(TOKEN, &["Alpha", "Beta"]);
    let book = load_book(&room.file()).unwrap();
    let copy = room.folder.0.join("copy.json");
    save_book(&copy, &book).unwrap();
    assert_eq!(load_book(&copy).unwrap(), book);
    assert_eq!(load_book(&room.folder.0.join("none.json")).unwrap(), Book::default());
    std::fs::write(room.file(), "{ broken").unwrap();
    assert!(room.desk.run(Order::Load).unwrap_err().cause.contains("not valid JSON"));
    assert!(room.desk.run(Order::Enable { org: "contoso".into(), account: "work@example.com".into(), on: false }).is_err());
    assert_eq!(std::fs::read_to_string(room.file()).unwrap(), "{ broken");
}

#[test]
fn routes_choose_who_reads_first() {
    let room = room();
    room.add(TOKEN, &["Alpha"]);
    let book = room.add("sekret-code", &["Alpha"]);
    let place = book.place("contoso", "Alpha").unwrap();
    assert_eq!((place.work.as_deref(), place.code.as_deref()), (Some("work@example.com"), Some("code@example.com")));
    let (snapshot, errors) = load_snapshot_with(&*room.web, room.desk.connections().unwrap());
    assert_eq!(errors.len(), 0, "{errors:?}");
    assert_eq!(snapshot.projects[0].account, "work@example.com");
    let urls = room.web.urls();
    assert!(!urls.iter().any(|u| u.contains("/Beta/")), "only saved projects are read");
}

#[test]
fn a_project_without_a_work_account_shows_no_sync_error() {
    let room = room();
    let book = room.add("sekret-code", &["Alpha"]);
    assert_eq!(book.places[0].work, None);
    let (_, errors) = load_snapshot_with(&*room.web, room.desk.connections().unwrap());
    assert_eq!(errors.len(), 0, "{errors:?}");
}

#[test]
fn one_pat_signs_in_once_for_many_projects() {
    let room = room();
    room.add(TOKEN, &["Alpha", "Beta"]);
    let before = room.web.urls().len();
    load_snapshot_with(&*room.web, room.desk.connections().unwrap());
    let urls = room.web.urls().split_off(before);
    assert_eq!(urls.iter().filter(|u| u.contains("connectionData")).count(), 1);
}

#[test]
fn disable_and_remove_leave_the_other_accounts() {
    let room = room();
    room.add(TOKEN, &["Alpha", "Beta"]);
    room.add("sekret-code", &["Alpha"]);
    let off = Order::Enable { org: "contoso".into(), account: "code@example.com".into(), on: false };
    room.change(off);
    let found = room.desk.connections().unwrap();
    assert!(found.connections.iter().all(|c| c.account.as_deref() == Some("work@example.com")));
    assert_eq!(room.vault.names().len(), 2);

    let book = room.change(Order::Remove { org: "contoso".into(), account: "work@example.com".into() });
    assert_eq!(room.vault.names(), ["contoso/code@example.com"]);
    assert_eq!(book.places.iter().map(|p| p.project.as_str()).collect::<Vec<_>>(), ["Alpha"]);
    assert_eq!((book.places[0].work.clone(), book.places[0].confirmed), (None, false));
}

#[test]
fn a_locked_keychain_changes_nothing() {
    let room = room();
    room.add(TOKEN, &["Alpha"]);
    let before = std::fs::read_to_string(room.file()).unwrap();
    *room.vault.locked.lock().unwrap() = true;
    let error = room.desk.run(Order::Remove { org: "contoso".into(), account: "work@example.com".into() }).unwrap_err();
    assert!(error.cause.contains(STORE) && error.fix.contains("still here"));
    assert_eq!(std::fs::read_to_string(room.file()).unwrap(), before);
    let found = room.desk.connections().unwrap();
    assert!(found.connections.is_empty() && found.problems[0].contains(&format!("cannot read the {STORE}")));
    *room.vault.locked.lock().unwrap() = false;
    assert_eq!(room.desk.connections().unwrap().connections.len(), 1);
}

#[test]
fn a_failed_file_write_puts_the_old_pat_back() {
    let room = room();
    let book = room.add(TOKEN, &["Alpha"]);
    std::fs::create_dir_all(room.file().with_extension("part")).unwrap();
    let order = Order::Save { holder: book.holders[0].clone(), places: Vec::new(), token: Some(Secret::new("sekret-new".into())) };
    assert!(room.desk.run(order).unwrap_err().cause.contains("cannot write"));
    assert!(room.vault.holds(&vault_name("contoso", "work@example.com"), TOKEN));
}

#[test]
fn check_again_updates_the_access_and_the_time() {
    let room = room();
    let mut book = room.add(TOKEN, &["Alpha"]);
    book.holders[0].access[0].work = Finding::untested("");
    save_book(&room.file(), &book).unwrap();
    let book = room.change(Order::Check { org: "contoso".into(), account: "work@example.com".into() });
    assert!(book.holders[0].access[0].work.ok());
    assert_eq!(book.holders[0].checked, "2026-02-03T09:00");
}

#[test]
fn import_keeps_one_pat_for_each_account_and_never_changes_the_old_file() {
    let room = room();
    let old = room.folder.0.join("old.json");
    std::fs::write(&old, OLD).unwrap();
    let Ok(Done::Book { can_import, .. }) = room.desk.run(Order::Load) else { panic!() };
    assert!(can_import);
    let Ok(Done::Book { book, notes, can_import }) = room.desk.run(Order::Import) else { panic!() };
    assert!(!can_import && book.imported);
    assert_eq!(std::fs::read_to_string(&old).unwrap(), OLD);
    assert_eq!(room.vault.names(), ["contoso/code@example.com", "contoso/work@example.com"]);
    assert!(room.vault.holds("contoso/work@example.com", "sekret-work"));
    let work = book.holder("contoso", "work@example.com").unwrap();
    assert_eq!(work.projects(), ["Alpha", "Beta"]);
    let place = book.place("contoso", "Alpha").unwrap();
    assert_eq!((place.code.as_deref(), place.confirmed), (Some("code@example.com"), false));
    let notes = notes.join("\n");
    assert!(notes.contains("`two`") && notes.contains("one PAT for each organization"), "{notes}");
    assert!(notes.contains("`dead`") && notes.contains("fabrikam") && !notes.contains("sekret"), "{notes}");
    assert!(!std::fs::read_to_string(room.file()).unwrap().contains("sekret"));
}

#[test]
fn import_adds_the_projects_that_have_your_pull_requests() {
    let folder = Folder::new();
    let old = folder.0.join("old.json");
    std::fs::write(&old, r#"{"tenants":{"code":{"org":"contoso","project":"Alpha","token":"sekret-code"}}}"#).unwrap();
    let web = Fake::default()
        .on(Method::Get, "_apis/projects", names(&["Alpha", "Delta", "Quiet"]))
        .on(Method::Get, "contoso/Delta/_apis/git/pullrequests", ok(json!({"value": [{"pullRequestId": 1}]})))
        .on(Method::Get, "contoso/Quiet/_apis/git/pullrequests", ok(json!({"value": []})));
    let web = web.on(Method::Get, "_apis/connectionData", identity("id-code", "code@example.com", "Code"));
    let desk = Desk::new(Arc::new(web), Arc::new(FakeVault::default()), &folder.0, Some(old), String::new);
    let Ok(Done::Book { book, notes, .. }) = desk.run(Order::Import) else { panic!() };
    assert_eq!(book.holders[0].projects(), ["Alpha", "Delta"]);
    assert_eq!(book.place("contoso", "Delta").unwrap().code.as_deref(), Some("code@example.com"));
    assert!(notes.join(" ").contains("Added Delta on contoso"));
}

#[test]
fn a_pat_for_two_organizations_gives_a_warning() {
    let room = room();
    let book = room.add(TOKEN, &["Alpha"]);
    let holder = xtstack_core::accounts::account_book::Holder { org: "fabrikam".into(), ..book.holders[0].clone() };
    let save = |token: &str| match room
        .desk
        .run(Order::Save { holder: holder.clone(), places: Vec::new(), token: Some(Secret::new(token.into())) })
        .unwrap()
    {
        Done::Book { notes, .. } => notes,
        other => panic!("{other:?}"),
    };
    let notes = save(TOKEN);
    assert!(notes.len() == 1 && notes[0].contains("fabrikam and contoso") && !notes[0].contains("sekret"), "{notes:?}");
    assert!(save("sekret-other").is_empty());
}
