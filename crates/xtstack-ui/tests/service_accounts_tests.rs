//! The accounts screen with GitHub, GitLab and Jira. The answer of each service is invented.

mod support;
#[path = "../../xtstack-core/tests/support/mod.rs"]
mod web;

use std::sync::{Arc, Mutex};

use rune::{Key, Mods};
use support::Page;
use web::{Fake, FakeVault, Folder};
use xtstack_core::accounts::account_book::{Access, Finding, Reach};
use xtstack_core::accounts::account_desk::{Desk, Done, Order, Trouble};
use xtstack_core::accounts::check_access::Verdict;
use xtstack_core::connectors::provider::Provider;
use xtstack_ui::app::{App, Mode, Step};

type Mail = Arc<Mutex<Vec<(u32, Result<Done, Trouble>)>>>;

type Asks = Arc<Mutex<Vec<(String, Option<String>, bool)>>>;

struct Live {
    page: Page,
    vault: Arc<FakeVault>,
    mail: Mail,
    /// What each check asked for: the place, the account, and if it had a typed token.
    asked: Asks,
    _folder: Folder,
}

fn verdict(org: &str, account: Option<&str>) -> Verdict {
    let project = org.rsplit('/').next().unwrap().to_owned();
    let refused = Finding { reach: Reach::NoAccess, note: "HTTP 403. The token cannot read checks.".into() };
    Verdict {
        org: org.into(),
        account: account.unwrap_or("octo").into(),
        display_name: "Octo Demo".into(),
        listing: Finding::reads(),
        projects: vec![project.clone()],
        access: vec![Access { project, work: Finding::reads(), code: Finding::reads(), build: refused }],
        ..Verdict::default()
    }
}

impl Live {
    fn start() -> Live {
        let (folder, vault) = (Folder::new(), Arc::new(FakeVault::default()));
        let desk = Desk::new(Arc::new(Fake::default()), vault.clone(), &folder.0, None, || "2026-02-03T09:00".into());
        let mut live =
            Live { page: Page::new(|| App::empty(Mode::Live), true), vault, mail: Mail::default(), asked: Arc::default(), _folder: folder };
        let (mail, asked) = (live.mail.clone(), live.asked.clone());
        live.page.rt.update(|s, tx| {
            s.keyring.sender = Some(Arc::new(move |ticket, order: Order| {
                let done = match order {
                    Order::Verify { org, token, expect, .. } => {
                        let done = Ok(Done::Verdict(verdict(&org, expect.as_deref())));
                        asked.lock().unwrap().push((org, expect, token.is_some()));
                        done
                    }
                    order => desk.run(order),
                };
                mail.lock().unwrap().push((ticket, done));
            }));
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
        self.page.settle();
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

    fn provider(&self) -> Provider {
        self.page.rt.state.keyring.flow.as_ref().unwrap().provider
    }

    fn asked(&self) -> (String, Option<String>, bool) {
        self.asked.lock().unwrap().last().unwrap().clone()
    }

    fn add(&mut self, address: &str) {
        self.paste(address);
        (0..2).for_each(|_| self.next());
        assert_eq!(self.step(), Some(Step::Token));
        self.paste("sekret");
        (0..3).for_each(|_| self.next());
        assert_eq!(self.step(), None);
    }
}

#[test]
fn a_github_repository_is_added_with_the_keyboard_only() {
    let mut live = Live::start();
    assert_eq!(live.provider(), Provider::AzureDevOps);
    live.paste("https://github.com/octo/web/pulls");
    assert_eq!(live.provider(), Provider::GitHub, "the address selects the service");
    assert!(live.page.under("flow-parsed").contains("Repository octo/web on GitHub"));
    live.next();
    assert_eq!(live.step(), Some(Step::Scopes));
    let body = live.page.under("flow-body");
    assert!(body.contains("Pull requests") && body.contains("github.com/settings") && !body.contains("PAT"), "{body}");
    live.next();
    live.paste("sekret");
    live.next();
    assert_eq!((live.step(), live.asked()), (Some(Step::Access), ("github:octo/web".into(), None, true)));
    let access = live.page.under("flow-access");
    assert!(access.contains("Checks (read) in web") && access.contains("HTTP 403") && !access.contains("Work Items"), "{access}");
    live.next();
    assert_eq!(live.step(), Some(Step::Summary), "a repository has no projects to choose");
    assert!(live.vault.names().is_empty(), "nothing is saved before Save");
    live.next();
    assert_eq!((live.step(), live.vault.names()), (None, vec!["github:github.com/octo".to_owned()]));
    assert!(live.page.says("Saved octo on octo/web. The token is in the "));
    let place = live.page.rt.state.keyring.book.places[0].clone();
    assert_eq!((place.org.as_str(), place.project.as_str(), place.code.as_deref()), ("github:octo/web", "web", Some("octo")));
}

#[test]
fn a_second_repository_needs_no_new_token() {
    let mut live = Live::start();
    live.add("github.com/octo/web");
    live.click("more-github:octo/web/octo");
    assert_eq!((live.step(), live.provider()), (Some(Step::Address), Provider::GitHub));
    live.paste("api");
    assert!(live.page.under("flow-parsed").contains("octo/api"), "the owner is there already");
    assert!(live.page.says("octo, with its saved token"));
    live.next();
    assert_eq!((live.step(), live.asked()), (Some(Step::Access), ("github:octo/api".into(), Some("octo".into()), false)));
    (0..2).for_each(|_| live.next());
    assert_eq!((live.step(), live.vault.names().len()), (None, 1));
    assert_eq!(live.page.rt.state.keyring.book.holders.len(), 2);
    assert!(live.page.under("accounts-state").contains("1 token, 1 service, 2 projects"));

    // The first one goes: the token stays for the other.
    live.click("remove-github:octo/web/octo");
    let text = live.page.under("remove-body");
    assert!(text.contains("The token stays") && text.contains("because octo/api uses it too") && !text.contains("deletes"), "{text}");
    live.click("remove-confirm");
    assert_eq!((live.vault.names().len(), live.page.rt.state.keyring.book.holders.len()), (1, 1));
    // The last one goes through its project row, and asks first too.
    live.click("drop-github:octo/api/api");
    let text = live.page.under("remove-body");
    assert!(text.contains("deletes the token") && text.contains("on GitHub") && !text.contains("PAT"), "{text}");
    live.click("remove-confirm");
    assert!(live.vault.names().is_empty() && live.page.rt.state.keyring.book.holders.is_empty());
}

#[test]
fn jira_asks_for_the_email() {
    let mut live = Live::start();
    live.click("flow-service-jira");
    live.paste("example.atlassian.net/KEY");
    (0..2).for_each(|_| live.next());
    assert_eq!(live.step(), Some(Step::Token));
    live.paste("octo");
    assert!(live.page.under("flow-blocked").contains("Enter the email"));
    live.paste("@example.com");
    live.page.press(Key::Enter, Mods::default());
    live.paste("sekret");
    live.next();
    assert_eq!(live.asked(), ("jira:example.atlassian.net/KEY".into(), Some("octo@example.com".into()), true));
    let access = live.page.under("flow-access");
    assert!(access.contains("Issues (read)") && !access.contains("Checks"), "Jira has no code: {access}");
    live.next();
    assert!(live.page.says("Jira has no code"));
    live.next();
    assert_eq!(live.vault.names(), ["jira:example.atlassian.net/octo@example.com"]);
}

#[test]
fn a_token_does_not_go_to_another_service() {
    let mut live = Live::start();
    live.paste("github.com/octo/web");
    (0..2).for_each(|_| live.next());
    live.paste("sekret");
    let typed = |live: &Live| live.page.rt.state.keyring.flow.as_ref().is_some_and(|f| !f.token.is_empty());
    assert!(typed(&live));
    for _ in 0..2 {
        live.click("flow-back");
    }
    live.page.rt.update(|s, _| {
        s.keyring.flow.as_mut().unwrap().address = rune::TextEdit::new("gitlab.example.com/group/web");
        s.flow_address_typed();
    });
    live.next();
    assert_eq!((live.provider(), live.step(), typed(&live)), (Provider::GitLab, Some(Step::Scopes), false));
}

#[test]
fn a_new_token_names_the_other_repositories_that_use_it() {
    let mut page = Page::scene("replace-token-shared", true);
    assert!(page.under("flow-sharers").contains("north-demo/harbour-api"));
    page = Page::scene("add-github-access", true);
    let text = page.under("flow-replaces");
    assert!(text.contains("north-demo/harbour-api and north-demo/harbour-web"), "{text}");
}

#[test]
fn an_azure_devops_address_looks_as_before() {
    let page = Page::scene("add-address", true);
    assert!(page.under("flow-parsed").contains("Organization north-demo, project Harbour"));
    assert!(!page.has("accounts-services") && Page::scene("accounts", true).under("accounts-state").contains("PATs"));
    let list = Page::scene("accounts-services", true);
    for text in ["Accounts and tokens", "north-demo/harbour-web", "river-demo/tools/lantern", "GitHub", "Jira has no code"] {
        assert!(list.says(text), "{text}");
    }
    assert!(!list.under("accounts-list").contains("github:"), "a raw place name is on the screen");
}

#[test]
fn the_new_scenes_fit_with_large_text() {
    let mut bad = Vec::new();
    for (name, _) in xtstack_ui::demo::scenes::ALL
        .iter()
        .filter(|(n, _)| n.starts_with("add-") || n.starts_with("accounts-") || n.starts_with("replace-"))
    {
        for scale in [100, 125] {
            let mut page = Page::scene_at(name, true, (1100.0, 640.0));
            page.set_scale(scale);
            bad.extend(page.overflows().into_iter().map(|o| format!("{name} {scale}%: {o:?}")));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
