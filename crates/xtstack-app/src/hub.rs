use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime};

use rune::Tx;
use rune_notify::{Click, Notification, Permission};
use xtstack_core::accounts::account_desk::{Desk, Order};
use xtstack_core::ado_http::client::Transport as _;
use xtstack_core::ado_http::read_helpers::Limits;
use xtstack_core::ado_http::share::Shared;
use xtstack_core::data::read_dispatch::Read;
use xtstack_core::data::write_dispatch::Write;
use xtstack_core::data::{live_pulse, read_dispatch, read_snapshot};
use xtstack_core::home::home_events::Event;
use xtstack_core::home::home_view_model::Target;
use xtstack_core::home::read_home;
use xtstack_core::home::read_home::HomeAsk;
use xtstack_core::model::{ItemRef, PrKey, Project, PullRequest, Snapshot};
use xtstack_core::pull_requests::read_pr_files;
use xtstack_core::runs::run_model::RunAsk;
use xtstack_core::storage::store::Shelf;
use xtstack_core::storage::{store, write_log};
use xtstack_core::work_items::{read_item, read_item_lists};
use xtstack_ui::app::{App as State, Keep, Notifier, Saver, Screen, Stored, keep};

const FLUSH: Duration = Duration::from_secs(3);
const LOG_LINES: usize = 50;
/// Long enough for the two list loads of one tick to meet, short enough for a manual refresh.
const SHARE: Duration = Duration::from_secs(10);

pub type Change = Box<dyn FnOnce(&mut State, &mut Tx) + Send>;
pub type Post = Arc<dyn Fn(Change) + Send + Sync>;
pub type Spawn = fn(&'static str, Box<dyn FnOnce() + Send>);

pub enum Chore {
    Keep(Box<Keep>),
    Forget(String, String),
    Flush(Sender<()>),
}

#[derive(Clone)]
pub struct Hub {
    pub desk: Arc<Desk>,
    pub shelf: Arc<Shelf>,
    pub queries: PathBuf,
    pub data: PathBuf,
    pub post: Post,
    pub spawn: Spawn,
    pub chores: Sender<Chore>,
}

pub fn keep_house(shelf: &Shelf, post: &Post, chores: Receiver<Chore>) {
    let mut told = false;
    for chore in chores {
        let result = match chore {
            Chore::Keep(what) => keep(shelf, &what),
            Chore::Forget(org, account) => shelf.forget(&org, &account),
            Chore::Flush(done) => {
                let _ = done.send(());
                Ok(())
            }
        };
        if let Err(error) = result
            && !told
        {
            told = true;
            post(Box::new(move |s, _| s.notice = Some(format!("Drafts and settings are not saved: {error}"))));
        }
    }
}

pub fn settle_focus(s: &mut State, tx: &mut Tx, screen: Screen) {
    if s.screen == screen && !s.has_dialog() && s.open_menu.is_none() && !tx.text_focused() {
        s.focus_screen(tx);
    }
}

/// The notification center of macOS, Windows or the Linux desktop.
struct Toasts(Post);

impl Notifier for Toasts {
    fn post(&self, event: &Event) {
        rune_notify::post(&toast(event));
    }

    fn check(&self) {
        let post = self.0.clone();
        rune_notify::permission(move |now| learn(&post, now));
    }

    fn test(&self) {
        rune_notify::post(&Notification::new("test", "XTStack can reach you").body("This is a test banner."));
    }

    fn settings(&self) {
        if rune_notify::open_settings().is_err() {
            (self.0)(Box::new(|s, _| s.notice = Some("The settings of the system did not open.".into())));
        }
    }
}

fn learn(post: &Post, now: Permission) {
    let shown = match now {
        Permission::Allowed | Permission::Provisional => Some(true),
        Permission::Denied => Some(false),
        _ => None,
    };
    post(Box::new(move |s, _| s.dash.banners = shown));
}

fn toast(event: &Event) -> Notification {
    // The same subject has the same name, so a new banner replaces the old one.
    let (name, org, project, account, id) = match &event.target {
        Target::Pr(PrKey { place, repo, id }) => (format!("{}/{repo}/{id}", place.org), &place.org, &place.project, &place.account, id),
        Target::Item(item) => (format!("{}/item/{}", item.org, item.id), &item.org, &item.project, &item.account, &item.id),
    };
    let body = [&event.title, &event.detail].into_iter().filter(|part| !part.is_empty()).map(String::as_str).collect::<Vec<_>>().join("\n");
    let mut out = Notification::new(name.to_lowercase(), &event.text)
        .body(body)
        .info("org", org)
        .info("project", project)
        .info("account", account)
        .info("id", id.to_string());
    if let Target::Pr(key) = &event.target {
        out = out.info("repo", &key.repo);
    }
    if let Some(thread) = event.thread {
        out = out.info("thread", thread.to_string());
    }
    out
}

pub fn clicked(click: &Click) -> Option<(Target, Option<u32>)> {
    let part = |name: &str| click.get(name).map(str::to_owned);
    let place = Project { org: part("org")?, project: part("project")?, account: part("account")? };
    let id = click.get("id")?.parse().ok()?;
    let target = match part("repo") {
        Some(repo) => Target::Pr(PrKey { place, repo, id }),
        None => Target::Item(ItemRef {
            org: place.org,
            project: place.project,
            account: place.account,
            id,
            kind: String::new(),
            title: String::new(),
            state: String::new(),
            assigned_to: String::new(),
            remaining: None,
        }),
    };
    Some((target, click.get("thread").and_then(|t| t.parse().ok())))
}

impl Hub {
    fn run(&self, name: &'static str, work: impl FnOnce(&Hub) -> Option<Change> + Send + 'static) {
        let hub = self.clone();
        (self.spawn)(
            name,
            Box::new(move || {
                if let Some(change) = work(&hub) {
                    (hub.post)(change);
                }
            }),
        );
    }

    pub fn flush(&self) {
        let (done, wait) = channel();
        if self.chores.send(Chore::Flush(done)).is_ok() {
            let _ = wait.recv_timeout(FLUSH);
        }
    }

    pub fn install(&self, s: &mut State, tx: &mut Tx) {
        s.restore(Stored::read(&self.shelf));
        let chores = self.chores.clone();
        s.dash.keeper = Some(Arc::new(move |what| {
            let _ = chores.send(Chore::Keep(Box::new(what)));
        }));
        let last = self.clone();
        s.dash.flusher = Some(Arc::new(move || last.flush()));
        let shared = Arc::new(Shared::new(SHARE));
        let (desk, lists) = (self.desk.clone(), shared.clone());
        // Not `forget`: a refresh does not change who you are, the work item types or the content of a file.
        s.fresh = Some(Arc::new(move || lists.over(desk.transport()).stale()));
        self.install_reads(s, shared.clone());
        self.install_writes(s, shared);
        s.dash.notifier = Some(Arc::new(Toasts(self.post.clone())));
        if !cfg!(test) {
            // Ask now. Without this, macOS asks only when the first banner is posted, and can hold it back.
            let post = self.post.clone();
            rune_notify::request_permission(move |now| learn(&post, now));
        }
        match store::load_queries(&self.queries) {
            Ok(queries) => {
                let path = self.queries.clone();
                s.queries.locals = queries;
                s.queries.saver = Some(Arc::new(move |queries: &[store::LocalQuery]| store::save_queries(&path, queries)) as Saver);
            }
            Err(error) => s.notice = Some(error),
        }
        s.show(Screen::Home, tx);
        s.load_accounts(tx);
        s.check_update();
    }

    fn install_reads(&self, s: &mut State, shared: Arc<Shared>) {
        let hub = self.clone();
        s.loader = Some(Arc::new(move |pr: PullRequest| {
            hub.run("ado-pr-detail", move |hub| {
                let detail = hub
                    .desk
                    .connections()
                    .and_then(|found| read_pr_files::load_pr_detail_with(hub.desk.transport(), found, &pr, Limits::default()));
                Some(Box::new(move |s, tx| {
                    s.receive_detail(&format!("{}/{}/{}", pr.org, pr.repo, pr.id), detail);
                    settle_focus(s, tx, Screen::PrReview);
                }))
            });
        }));
        let hub = self.clone();
        s.item_loader = Some(Arc::new(move |wanted: ItemRef| {
            hub.run("ado-item-detail", move |hub| {
                let detail =
                    hub.desk.connections().and_then(|found| read_item::load_item_detail_with(hub.desk.transport(), found, &wanted));
                Some(Box::new(move |s, _| s.receive_item(&wanted.org, wanted.id, detail)))
            });
        }));
        let hub = self.clone();
        s.asker = Some(Arc::new(move |ticket: u32, request: read_dispatch::Request| {
            hub.run("ado-screen", move |hub| {
                let reply = hub.desk.connections().and_then(|found| read_dispatch::answer_with(hub.desk.transport(), found, &request));
                Some(Box::new(move |s, _| s.answer(ticket, reply)))
            });
        }));
        let hub = self.clone();
        let lists = shared.clone();
        s.freshen = Some(Arc::new(move || lists.over(hub.desk.transport()).stale()));
        let hub = self.clone();
        let lists = shared.clone();
        s.live.lister = Some(Arc::new(move |skip: Vec<String>| {
            let lists = lists.clone();
            hub.run("ado-items", move |hub| {
                let items =
                    hub.desk.connections().map(|found| read_item_lists::load_items_with(&lists.over(hub.desk.transport()), &found, &skip));
                Some(Box::new(move |s, _| s.receive_items(items)))
            });
        }));
        let lists = shared.clone();
        let hub = self.clone();
        s.refresher = Some(Arc::new(move || {
            let lists = lists.clone();
            hub.run("ado-snapshot", move |hub| {
                let snapshot = match hub.desk.connections() {
                    Ok(found) => {
                        let early = |snapshot: Snapshot| {
                            (hub.post)(Box::new(move |s, tx| {
                                let first = s.loading;
                                s.receive_early(snapshot);
                                if first {
                                    settle_focus(s, tx, s.screen);
                                }
                            }));
                        };
                        read_snapshot::load_snapshot_early(&lists.over(hub.desk.transport()), found, Some(&early)).0
                    }
                    Err(error) => Snapshot { errors: vec![error], ..Snapshot::default() },
                };
                Some(Box::new(move |s, tx| {
                    let first = s.loading;
                    s.receive(snapshot);
                    if first {
                        settle_focus(s, tx, s.screen);
                    }
                }))
            });
        }));
        let hub = self.clone();
        s.library.reader = Some(Arc::new(move |ticket: u32, read: Read| {
            hub.run("ado-read", move |hub| {
                let data = hub.desk.read(&read);
                Some(Box::new(move |s, tx| s.receive_read(ticket, data, tx)))
            });
        }));
        let hub = self.clone();
        s.dash.loader = Some(Arc::new(move |ask: HomeAsk| {
            let shared = shared.clone();
            hub.run("ado-home", move |hub| {
                let load = hub.desk.connections().map(|found| read_home::load_home_with(&shared.over(hub.desk.transport()), found, &ask));
                Some(Box::new(move |s, _| s.receive_home(load)))
            });
        }));
        let hub = self.clone();
        s.live.loader = Some(Arc::new(move |ask: live_pulse::PulseAsk| {
            hub.run("ado-pulse", move |hub| {
                let pulse = hub.desk.connections().map(|found| live_pulse::load_pulse_with(hub.desk.transport(), found, &ask));
                Some(Box::new(move |s, _| s.receive_pulse(pulse)))
            });
        }));
        let hub = self.clone();
        s.update_loader = Some(Arc::new(move || {
            hub.run("xtstack-update", |hub| {
                let result = xtstack_core::settings::release_check::check(hub.desk.transport());
                Some(Box::new(move |s, _| s.receive_update(result)))
            });
        }));
        let hub = self.clone();
        s.update_downloader = Some(Arc::new(move |version: String, assets: Vec<xtstack_core::settings::release_check::Asset>| {
            hub.run("xtstack-update-download", move |hub| {
                let result = xtstack_platform::updater::stage_download(&hub.data, &version, &assets);
                Some(Box::new(move |s, _| s.receive_update_staged(&version, result)))
            });
        }));
        let hub = self.clone();
        s.runs.sender = Some(Arc::new(move |ask: RunAsk| {
            hub.run("xt-runs", move |_| {
                let reply = xtstack_platform::rex_sessions::answer(ask);
                Some(Box::new(move |s, tx| s.receive_runs(reply, tx)))
            });
        }));
        s.update_restarter = Some(Arc::new(|staged: &std::path::Path, version: &str| xtstack_platform::updater::restart(staged, version)));
    }

    fn install_writes(&self, s: &mut State, shared: Arc<Shared>) {
        let hub = self.clone();
        s.out.writer = Some(Arc::new(move |ticket: u32, write: Write, reviewed: SystemTime| {
            let shared = shared.clone();
            hub.run("ado-write", move |hub| {
                let result = hub.desk.write(&write, reviewed);
                shared.forget();
                Some(Box::new(move |s, tx| s.receive_write(ticket, result, tx)))
            });
        }));
        let hub = self.clone();
        s.keyring.sender = Some(Arc::new(move |ticket: u32, order: Order| {
            hub.run("ado-accounts", move |hub| {
                let gone = if let Order::Remove { org, account } = &order { Some((org.clone(), account.clone())) } else { None };
                let done = hub.desk.run(order);
                let gone = gone.filter(|_| done.is_ok());
                if let Some((org, account)) = gone.clone() {
                    let _ = hub.chores.send(Chore::Forget(org, account));
                }
                Some(Box::new(move |s, tx| {
                    if let Some((org, account)) = gone {
                        s.drop_told(&org, &account);
                    }
                    s.receive_account(ticket, done, tx);
                }))
            });
        }));
        let audit = self.desk.audit_file();
        s.dash.auditor = Some(Arc::new(move || write_log::last_writes(&audit, LOG_LINES)));
    }
}

#[cfg(test)]
#[path = "../../xtstack-core/tests/support/mod.rs"]
mod support;

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use rune::{Env, Runtime, TextEdit};
    use serde_json::json;
    use xtstack_core::accounts::account_book::{Access, Book, Holder, Place, save_book};
    use xtstack_core::accounts::credentials::Secret;
    use xtstack_core::ado_http::client::Method;
    use xtstack_core::data::write_edits::ItemPatch;
    use xtstack_core::home::home_events::EventKind;
    use xtstack_core::storage::store::Draft;
    use xtstack_ui::app::{Mode, UpdateState};

    use super::support::{Fake, FakeVault, Folder, identity, json as ok};
    use super::*;

    const ME: &str = "work@example.com";

    struct Room {
        folder: Folder,
        web: Arc<Fake>,
        vault: Arc<FakeVault>,
        hub: Hub,
        changes: Arc<Mutex<Vec<Change>>>,
        rt: Runtime<State>,
    }

    fn item() -> serde_json::Value {
        json!({"id": 7, "rev": 3, "fields": {
            "System.WorkItemType": "Task", "System.Title": "Old title", "System.State": "Active",
            "System.TeamProject": "Alpha", "System.IterationPath": "Alpha", "System.AreaPath": "Alpha",
            "System.ChangedDate": "2026-02-01T00:00:00Z",
            "System.AssignedTo": {"displayName": "Work", "uniqueName": ME}
        }})
    }

    fn web() -> Fake {
        let mut saved = item();
        saved["rev"] = json!(4);
        saved["fields"]["System.Title"] = json!("New title");
        Fake::default()
            .on(Method::Get, "_apis/connectionData", identity("id-work", ME, "Work"))
            .on(Method::Post, "_apis/wit/wiql", ok(json!({"workItems": [{"id": 7}]})))
            .on(Method::Post, "_apis/wit/workitemsbatch", ok(json!({"value": [item()]})))
            .on(Method::Patch, "_apis/wit/workitems/7", ok(saved))
            .on(Method::Get, "_apis/wit/workitems/7", ok(item()))
            .on(Method::Get, "_apis/git/pullrequests", ok(json!({"value": []})))
            .on(
                Method::Get,
                "api.github.com/repos/PersieDaCoder/xtstack/releases/latest",
                ok(json!({
                    "tag_name": concat!("v", env!("CARGO_PKG_VERSION")),
                    "name": concat!("XTStack ", env!("CARGO_PKG_VERSION")),
                    "html_url": concat!("https://github.com/PersieDaCoder/xtstack/releases/tag/v", env!("CARGO_PKG_VERSION"))
                })),
            )
    }

    fn book() -> Book {
        let access = Access { project: "Alpha".into(), ..Access::default() };
        Book {
            holders: vec![Holder { org: "contoso".into(), account: ME.into(), enabled: true, access: vec![access], ..Holder::default() }],
            places: vec![Place {
                org: "contoso".into(),
                project: "Alpha".into(),
                work: Some(ME.into()),
                code: Some(ME.into()),
                confirmed: true,
            }],
            ..Book::default()
        }
    }

    fn start(folder: Folder, web: Arc<Fake>, vault: Arc<FakeVault>) -> Room {
        let desk = Arc::new(Desk::new(web.clone(), vault.clone(), &folder.0.join("config"), None, || "2026-02-03T09:00".into()));
        let changes: Arc<Mutex<Vec<Change>>> = Arc::default();
        let inbox = changes.clone();
        let post: Post = Arc::new(move |change| inbox.lock().unwrap().push(change));
        let shelf = Arc::new(Shelf::new(&folder.0.join("data")));
        let (chores, work) = channel();
        let (house, teller) = (shelf.clone(), post.clone());
        std::thread::spawn(move || keep_house(&house, &teller, work));
        let hub = Hub {
            desk,
            shelf,
            queries: folder.0.join("config").join("queries.json"),
            data: folder.0.join("data"),
            post,
            spawn: |_, work| work(),
            chores,
        };
        let rt = Runtime::new(State::empty(Mode::Live), xtstack_ui::view, xtstack_ui::SIZE, Env::new(true, 1.0));
        let mut room = Room { folder, web, vault, hub, changes, rt };
        let hub = room.hub.clone();
        room.rt.update(|s, tx| hub.install(s, tx));
        room.settle();
        room
    }

    fn room() -> Room {
        let folder = Folder::new();
        std::fs::create_dir_all(folder.0.join("config")).unwrap();
        std::fs::create_dir_all(folder.0.join("data")).unwrap();
        save_book(&folder.0.join("config").join("accounts.json"), &book()).unwrap();
        let vault = Arc::new(FakeVault::default());
        vault.kept.lock().unwrap().insert(xtstack_core::accounts::account_desk::vault_name("contoso", ME), Secret::new("tok-work".into()));
        start(folder, Arc::new(web()), vault)
    }

    impl Room {
        fn settle(&mut self) {
            for _ in 0..20 {
                self.rt.frame(0.1);
                let changes: Vec<Change> = self.changes.lock().unwrap().drain(..).collect();
                for change in changes {
                    self.rt.update(|s, tx| change(s, tx));
                }
            }
        }

        fn wrote(&self) -> usize {
            self.web.seen.lock().unwrap().iter().filter(|r| r.method == Method::Patch).count()
        }
    }

    #[test]
    fn the_app_starts_on_home_with_the_items_of_the_account() {
        let room = room();
        assert_eq!(room.rt.state.screen, Screen::Home);
        assert_eq!(room.rt.state.items.iter().map(|i| i.id).collect::<Vec<_>>(), [7]);
        assert_eq!(room.wrote(), 0);
    }

    #[test]
    fn the_two_loads_of_a_start_ask_who_you_are_once() {
        let room = room();
        // The start has run the list refresh. The Home read and one more refresh follow at once.
        (room.rt.state.dash.loader.clone().unwrap())(HomeAsk { deep: true, ..HomeAsk::default() });
        (room.rt.state.refresher.clone().unwrap())();
        let asked = |part: &str| room.web.urls().iter().filter(|url| url.contains(part)).count();
        assert_eq!(asked("connectionData"), 1);
        assert_eq!(asked("status=active&searchCriteria.creatorId"), 1);
        assert_eq!(asked("status=completed&searchCriteria.creatorId"), 1);
    }

    #[test]
    fn the_reads_after_a_change_do_not_get_a_shared_old_reply() {
        let room = room();
        let state = &room.rt.state;
        let asked = || room.web.urls().iter().filter(|url| url.contains("/wiql")).count();
        for clear in [state.fresh.clone().unwrap(), state.freshen.clone().unwrap()] {
            let before = asked();
            (state.refresher.clone().unwrap())();
            assert_eq!(asked(), before, "young replies are shared");
            clear();
            (state.live.lister.clone().unwrap())(Vec::new());
            assert_eq!(asked(), before + 1);
        }
    }

    #[test]
    fn a_confirmed_change_is_written_once_and_logged() {
        let mut room = room();
        room.rt.update(|s, _| {
            s.show(Screen::Work, &mut Tx::default());
            s.select_item(0);
            s.draft.as_mut().unwrap().title = TextEdit::new("New title");
            s.open_review();
        });
        room.settle();
        assert_eq!(room.wrote(), 0);
        room.rt.update(|s, _| s.confirm_review());
        room.settle();
        assert_eq!(room.wrote(), 1);
        assert_eq!((room.rt.state.items[0].title.as_str(), room.rt.state.items[0].rev), ("New title", 4));
        let log = room.rt.state.dash.auditor.as_ref().unwrap()();
        assert_eq!(log.len(), 1);
        assert!(log[0].who.contains(ME));
    }

    #[test]
    fn a_draft_and_the_list_are_back_after_a_restart() {
        let mut room = room();
        room.rt.update(|s, _| {
            s.show(Screen::Work, &mut Tx::default());
            s.select_item(0);
            s.draft.as_mut().unwrap().title = TextEdit::new("Half done");
            assert!(!s.may_leave());
        });
        room.hub.flush();
        assert!(matches!(room.hub.shelf.drafts().unwrap().as_slice(), [Draft::Item(ItemPatch { id: 7, .. })]));
        assert_eq!(room.hub.shelf.snapshot().unwrap().unwrap().snapshot.work_items.len(), 1);
        let Room { folder, vault, .. } = room;
        let next = start(folder, Arc::new(Fake::default()), vault);
        assert_eq!(next.rt.state.items.len(), 1);
        assert_eq!(next.rt.state.edited_keys().len(), 1);
        assert_eq!(next.wrote(), 0);
    }

    #[test]
    fn a_removed_account_leaves_no_cached_items() {
        let room = room();
        room.hub.flush();
        let sender = room.rt.state.keyring.sender.clone().unwrap();
        sender(99, Order::Remove { org: "contoso".into(), account: ME.into() });
        room.hub.flush();
        assert!(room.hub.shelf.snapshot().unwrap().unwrap().snapshot.work_items.is_empty());
        assert!(room.vault.names().is_empty());
        assert!(!room.folder.text().contains("tok-work"));
    }

    #[test]
    fn the_app_checks_the_remote_latest_build_on_start() {
        let room = room();
        let UpdateState::Latest { version, url } = &room.rt.state.update else {
            panic!("update state was {:?}", room.rt.state.update);
        };
        assert_eq!(version, env!("CARGO_PKG_VERSION"));
        assert_eq!(url, concat!("https://github.com/PersieDaCoder/xtstack/releases/tag/v", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn a_click_on_a_notification_finds_the_pull_request() {
        let target = Target::Pr(PrKey {
            place: Project { org: "contoso".into(), project: "Alpha".into(), account: ME.into() },
            repo: "Web App".into(),
            id: 11,
        });
        let event = Event {
            kind: EventKind::Comments,
            text: "2 new comments".into(),
            detail: "PR 11".into(),
            title: "A title".into(),
            target: target.clone(),
            thread: Some(4),
        };
        let note = toast(&event);
        let info = [("org", "contoso"), ("project", "Alpha"), ("account", ME), ("id", "11"), ("repo", "Web App"), ("thread", "4")];
        let click = Click { id: "x".into(), info: info.map(|(k, v)| (k.to_owned(), v.to_owned())).into() };
        assert_eq!(clicked(&click), Some((target, Some(4))));
        assert_eq!(
            note,
            info.iter().fold(Notification::new("contoso/web app/11", "2 new comments").body("A title\nPR 11"), |n, (k, v)| n.info(*k, *v))
        );
        assert_eq!(clicked(&Click::default()), None);
    }
}
