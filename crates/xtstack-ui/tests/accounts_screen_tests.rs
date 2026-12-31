mod support;
#[path = "../../xtstack-core/tests/support/mod.rs"]
mod web;

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use rune::{Key, Mods};
use serde_json::json;
use support::Page;
use web::{Fake, FakeVault, Folder, identity, json as ok, status};
use xtstack_core::accounts::account_desk::{Desk, Done, Order, Trouble};
use xtstack_core::ado_http::client::Method;
use xtstack_core::data::read_snapshot::load_snapshot_with;
use xtstack_ui::app::{App, Mode, Screen, Step};

const TOKEN: &str = "sekret-work";
const OLD: &str = r#"{"tenants":{"one":{"org":"contoso","project":"Alpha","token":"sekret-work"},"two":{"org":"contoso","project":"Alpha","token":"sekret-code"}}}"#;

fn fake() -> Fake {
    let none = || ok(json!({"value": [], "workItems": []}));
    let item = json!({"id": 7, "rev": 1, "fields": {"System.Title": "Seven", "System.State": "New", "System.WorkItemType": "Task", "System.TeamProject": "Alpha"}});
    Fake::default()
        .on(Method::Get, "contoso/_apis/connectionData as sekret-work", identity("id-work", "work@example.com", "Work"))
        .on(Method::Get, "contoso/_apis/connectionData as sekret-code", identity("id-code", "code@example.com", "Code"))
        .on(Method::Get, "_apis/connectionData", status(401))
        .on(Method::Get, "_apis/projects as sekret-work", ok(json!({"value": [{"name": "Alpha"}, {"name": "Beta"}]})))
        .on(Method::Get, "_apis/projects", status(401))
        .on(Method::Post, "_apis/wit/wiql as sekret-work", ok(json!({"workItems": [{"id": 7}]})))
        .on(Method::Post, "_apis/wit/wiql", status(401))
        .on(Method::Post, "_apis/wit/workitemsbatch", ok(json!({"value": [item]})))
        .on(Method::Get, "_apis/git/pullrequests as sekret-code", none())
        .on(Method::Get, "_apis/git/pullrequests", status(401))
        .on(Method::Get, "_apis/build/definitions", none())
}

type Mail = Arc<Mutex<Vec<(u32, Result<Done, Trouble>)>>>;

struct Live {
    page: Page,
    desk: Arc<Desk>,
    vault: Arc<FakeVault>,
    web: Arc<Fake>,
    folder: Folder,
    mail: Mail,
    reads: Arc<Mutex<usize>>,
    trees: RefCell<String>,
}

impl Live {
    fn start(old: bool) -> Live {
        let (folder, vault, web) = (Folder::new(), Arc::new(FakeVault::default()), Arc::new(fake()));
        let file = folder.0.join("old.json");
        if old {
            std::fs::write(&file, OLD).unwrap();
        }
        let desk = Arc::new(Desk::new(web.clone(), vault.clone(), &folder.0.join("app"), Some(file), || "2026-02-03T09:00".into()));
        let mut live = Live {
            page: Page::new(|| App::empty(Mode::Live), true),
            desk,
            vault,
            web,
            folder,
            mail: Mail::default(),
            reads: Arc::default(),
            trees: RefCell::default(),
        };
        let (desk, mail, reads) = (live.desk.clone(), live.mail.clone(), live.reads.clone());
        live.page.rt.update(|s, tx| {
            s.keyring.sender = Some(Arc::new(move |ticket, order: Order| mail.lock().unwrap().push((ticket, desk.run(order)))));
            s.refresher = Some(Arc::new(move || *reads.lock().unwrap() += 1));
            s.load_accounts(tx);
        });
        live.deliver();
        live
    }

    fn deliver(&mut self) {
        self.page.settle();
        for (ticket, done) in std::mem::take(&mut *self.mail.lock().unwrap()) {
            self.page.rt.update(|s, tx| s.receive_account(ticket, done, tx));
        }
        if std::mem::take(&mut *self.reads.lock().unwrap()) > 0 {
            let snapshot = load_snapshot_with(&*self.web, self.desk.connections().unwrap()).0;
            self.page.rt.update(|s, _| s.receive(snapshot));
        }
        self.page.settle();
        let seen: Vec<String> = self.page.all().into_iter().map(|e| format!("{e:?}")).collect();
        self.trees.borrow_mut().push_str(&seen.join("\n"));
    }

    fn enter(&mut self) {
        self.page.press(Key::Enter, Mods::default());
        self.deliver();
    }

    fn next(&mut self) {
        self.page.cmd(Key::Enter);
        self.deliver();
    }

    fn click(&mut self, key: &str) {
        self.page.click(key);
        self.deliver();
    }

    fn paste(&mut self, text: &str) {
        self.page.rt.paste(text);
        self.page.settle();
    }

    fn step(&self) -> Option<Step> {
        self.page.rt.state.keyring.flow.as_ref().map(|f| f.step)
    }

    fn add(&mut self, address: &str, token: &str) {
        self.paste(address);
        self.enter();
        assert_eq!(self.step(), Some(Step::Scopes));
        self.next();
        self.paste(token);
        self.enter();
    }
}

#[test]
fn first_run_adds_an_account_with_the_keyboard_only() {
    let mut live = Live::start(false);
    assert!(live.page.rt.state.screen == Screen::Accounts && !live.page.rt.state.loading);
    assert!(!live.page.has("flow-import"));
    live.add("https://dev.azure.com/contoso/Alpha/_boards", TOKEN);
    assert_eq!(live.step(), Some(Step::Access));
    assert!(live.page.under("flow-identity").contains("work@example.com"));
    let access = live.page.under("flow-access");
    assert!(access.contains("Code (read) in Alpha") && access.contains("No access") && access.contains("Not tested"), "{access}");
    assert!(live.vault.names().is_empty(), "nothing is saved before Save");
    live.next();
    assert!(live.page.has("pick-Alpha") && live.page.has("pick-Beta"));
    live.next();
    assert_eq!(live.step(), Some(Step::Summary));
    live.enter();
    assert_eq!(live.step(), Some(Step::Summary), "plain Enter must not save");
    live.next();
    assert_eq!(live.step(), None);
    assert!(live.vault.holds("contoso/work@example.com", TOKEN));
    assert!(live.page.says("The PAT is in the "));
    assert_eq!(live.page.rt.state.items.iter().map(|i| i.id).collect::<Vec<_>>(), [7], "the data is read without a restart");
    live.page.press(Key::Escape, Mods::default());
    assert_eq!(live.page.rt.state.screen, Screen::Home);
}

#[test]
fn the_pat_is_never_on_the_screen_or_in_a_file() {
    let mut live = Live::start(false);
    live.add("contoso", TOKEN);
    live.page.press(Key::Escape, Mods::default());
    live.deliver();
    assert_eq!(live.step(), Some(Step::Token));
    assert!(live.page.rt.state.keyring.flow.as_ref().is_some_and(|f| !f.token.is_empty()));
    live.next();
    live.next();
    live.click("pick-Alpha");
    live.next();
    live.next();
    let trees = live.trees.borrow();
    assert!(trees.contains("work@example.com") && !trees.contains("sekret"));
    assert!(!std::fs::read_to_string(live.folder.0.join("app/accounts.json")).unwrap().contains("sekret"));
}

#[test]
fn a_refused_pat_names_the_cause_and_keeps_the_step() {
    let mut live = Live::start(false);
    live.add("contoso", "sekret-dead");
    assert_eq!(live.step(), Some(Step::Token));
    let error = live.page.under("accounts-trouble");
    assert!(error.contains("401") && error.contains("contoso") && error.contains("token page"), "{error}");
}

#[test]
fn a_project_can_be_typed_when_the_pat_cannot_list_projects() {
    let mut live = Live::start(false);
    live.add("contoso", "sekret-code");
    live.next();
    assert!(live.page.has("flow-no-list") && live.page.disabled("flow-next"));
    live.paste("Alpha");
    live.enter();
    live.next();
    assert_eq!(live.step(), Some(Step::Summary));
    live.next();
    let place = live.page.rt.state.keyring.book.places[0].clone();
    assert_eq!((place.work, place.code.as_deref(), place.confirmed), (None, Some("code@example.com"), true));
}

#[test]
fn replace_refuses_the_pat_of_another_account_and_keeps_drafts() {
    let mut live = Live::start(false);
    live.add("contoso/Alpha", TOKEN);
    (0..3).for_each(|_| live.next());
    live.page.rt.update(|s, _| {
        s.go(Screen::Work);
        s.select_item(0);
        s.draft.as_mut().unwrap().title = rune::TextEdit::new("Mine");
        s.go(Screen::Accounts);
    });
    live.page.settle();
    live.click("replace-contoso/work@example.com");
    live.next();
    live.paste("sekret-code");
    live.enter();
    assert!(live.page.under("accounts-trouble").contains("belongs to code@example.com, not to work@example.com"));
    assert!(live.vault.holds("contoso/work@example.com", TOKEN));
    live.click("flow-cancel");
    live.click("replace-contoso/work@example.com");
    live.next();
    live.paste(TOKEN);
    (0..3).for_each(|_| live.next());
    assert_eq!(live.step(), None);
    assert_eq!(live.page.rt.state.draft.as_ref().unwrap().title.text, "Mine");
}

#[test]
fn import_waits_for_the_button_and_asks_for_the_routes() {
    let mut live = Live::start(true);
    assert!(live.vault.names().is_empty());
    live.click("flow-import");
    assert_eq!(live.vault.names(), ["contoso/code@example.com", "contoso/work@example.com"]);
    assert_eq!(std::fs::read_to_string(live.folder.0.join("old.json")).unwrap(), OLD);
    assert!(!live.page.has("accounts-import"), "the import is offered once");
    live.click("confirm-contoso/Alpha");
    assert!(live.page.rt.state.keyring.book.places[0].confirmed);
    assert!(!live.page.has("confirm-contoso/Alpha"));
}

#[test]
fn disable_remove_and_route_work_from_the_accounts_screen() {
    let mut live = Live::start(true);
    live.click("flow-import");
    live.click("toggle-contoso/code@example.com");
    assert!(live.page.under("account-contoso/code@example.com").contains("Off"));
    live.click("toggle-contoso/code@example.com");
    live.click("route-code-contoso/Alpha");
    live.click("route-code-contoso/Alpha-1");
    assert_eq!(live.page.rt.state.keyring.book.places[0].code.as_deref(), Some("work@example.com"));

    live.click("remove-contoso/work@example.com");
    live.enter();
    assert_eq!(live.vault.names().len(), 2, "plain Enter must not remove");
    live.click("remove-confirm");
    assert_eq!(live.vault.names(), ["contoso/code@example.com"]);
    assert!(live.page.rt.state.items.iter().all(|i| i.account != "work@example.com"));
    live.click("remove-contoso/code@example.com");
    live.click("remove-confirm");
    assert!(live.vault.names().is_empty() && live.page.rt.state.items.is_empty());
    live.page.cmd(Key::Command('2'));
    assert!(live.page.says("No account is on"));
    live.click("open-accounts");
    assert_eq!(live.page.rt.state.screen, Screen::Accounts);
}

#[test]
fn an_existing_account_adds_a_project_with_its_saved_pat() {
    let mut live = Live::start(false);
    live.add("contoso/Alpha", TOKEN);
    (0..3).for_each(|_| live.next());
    live.click("more-contoso/work@example.com");
    assert_eq!(live.step(), Some(Step::Projects));
    live.click("pick-Beta");
    live.next();
    live.next();
    let book = &live.page.rt.state.keyring.book;
    assert_eq!(book.holders[0].projects(), ["Alpha", "Beta"]);
    assert_eq!(book.places.len(), 2);
}

#[test]
fn the_token_goes_to_azure_devops_only() {
    let mut live = Live::start(false);
    live.add("contoso/Alpha", TOKEN);
    (0..3).for_each(|_| live.next());
    assert!(live.web.urls().iter().all(|u| u.starts_with("https://dev.azure.com/contoso/")));
}

#[test]
fn the_label_and_the_switcher_open_the_screen() {
    let mut page = Page::demo();
    page.click("account");
    assert_eq!(page.rt.state.screen, Screen::Accounts);
    assert!(page.has("accounts-list") && !page.under("rail").to_lowercase().contains("account"));
    page.press(Key::Escape, Mods::default());
    assert_eq!(page.rt.state.screen, Screen::Work);
    page.cmd(Key::Command('p'));
    let menu = page.under("project-content");
    assert!(menu.rfind("Add account or project") > menu.rfind("summit-demo / Compass"), "{menu}");
    page.typed("add acc");
    page.press(Key::Enter, Mods::default());
    assert!(page.has("flow-address"));
}

#[test]
fn demo_saves_nothing() {
    let mut page = Page::scene("add-pat", true);
    page.rt.update(|s, _| s.keyring.flow.as_mut().unwrap().token = rune::SecretInput::new("demo").single_line());
    page.settle();
    for _ in 0..2 {
        page.cmd(Key::Enter);
    }
    page.click("pick-Harbour");
    for _ in 0..2 {
        page.cmd(Key::Enter);
    }
    assert!(page.says("DEMO: nothing was saved. sam.demo@example.com on north-demo is in this window only."));
    assert!(page.has("account-north-demo/sam.demo@example.com"));
}

#[test]
fn a_pat_near_its_expiry_date_is_marked_everywhere() {
    let mut page = Page::scene("accounts-expiring", true);
    assert!(page.under("account").contains("2 PATs: first expired"));
    assert!(page.says("PAT expires in 6 days") && page.says("PAT expired on"));
    page.cmd(Key::Command('2'));
    assert!(page.under("account").contains("expired"));
    assert!(!Page::demo().has("pat-warning"));
}

#[test]
fn a_typed_expiry_date_is_in_the_future() {
    let mut page = Page::scene("add-pat", true);
    for (typed, want) in [("1/8", "2027-08-01"), ("+90", "expires on"), ("2020-01-01", "in the past"), ("soon", "Enter a date")] {
        page.rt.update(|s, _| s.keyring.flow.as_mut().unwrap().expires = rune::TextEdit::new(typed));
        page.settle();
        assert!(page.under("flow-body").contains(want), "{typed}: {}", page.under("flow-body"));
    }
}

#[test]
fn a_late_answer_after_cancel_is_ignored() {
    let mut live = Live::start(false);
    live.paste("contoso");
    live.enter();
    live.next();
    live.paste(TOKEN);
    live.page.press(Key::Enter, Mods::default());
    live.page.click("flow-cancel");
    live.deliver();
    assert_eq!(live.step(), None);
    assert!(live.vault.names().is_empty() && !live.page.has("accounts-trouble"));
}
