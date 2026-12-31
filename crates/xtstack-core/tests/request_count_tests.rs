//! How often and how much Azure DevOps is asked. Run with `--nocapture` to see the table.

use std::time::Duration;

use ado::*;
use xtstack_core::ado_http::cache::Cached;
use xtstack_core::ado_http::client::{HttpRequest, Method, Transport};
use xtstack_core::data::read_snapshot::{load_snapshot_early, load_snapshot_with};

mod ado;

/// Every test moves the same clock, so they take turns.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn turn() -> std::sync::MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

fn cached() -> Cached<Ado> {
    Cached::new(Ado::default()).with_clock(clock)
}

fn syncing(file: Option<std::path::PathBuf>) -> Cached<Ado> {
    cached().syncing(file)
}

fn count(urls: &[String], part: &str) -> usize {
    urls.iter().filter(|u| u.contains(part)).count()
}

fn titles(web: &dyn Transport) -> Vec<(u32, String)> {
    let mut items: Vec<_> = load_snapshot_with(web, found()).0.work_items.into_iter().map(|w| (w.id, w.title)).collect();
    items.sort();
    items
}

fn get(url: &str) -> HttpRequest {
    HttpRequest {
        method: Method::Get,
        url: url.into(),
        headers: vec![("Authorization".into(), basic("tok-work"))],
        body: None,
        max_bytes: 1 << 20,
    }
}

#[test]
fn request_counts_of_a_day() {
    let _turn = turn();
    let delay = Duration::from_millis(100);
    let plain = Ado { delay, ..Ado::default() };
    table("plain transport", &day(&plain, &plain));
    let web = Cached::new(Ado { delay, ..Ado::default() }).with_clock(clock);
    table("cached", &day(&web, web.inner()));
    let web = Cached::new(Ado { delay, ..Ado::default() }).with_clock(clock).syncing(None);
    table("cached + sync", &day(&web, web.inner()));
}

#[test]
fn the_identity_is_asked_once_per_pat() {
    let _turn = turn();
    let web = cached();
    load_snapshot_with(&web, found());
    load_snapshot_with(&web, found());
    assert_eq!(count(&web.inner().since(0), "connectionData"), 2);
    later(61);
    load_snapshot_with(&web, found());
    assert_eq!(count(&web.inner().since(0), "connectionData"), 4);
    web.forget();
    load_snapshot_with(&web, found());
    assert_eq!(count(&web.inner().since(0), "connectionData"), 6);
}

#[test]
fn a_refused_address_drops_the_identity_once() {
    let _turn = turn();
    struct Scoped(Ado);
    impl Transport for Scoped {
        fn send(&self, request: &HttpRequest) -> Result<xtstack_core::ado_http::client::HttpResponse, String> {
            let mut reply = self.0.send(request)?;
            if request.url.contains("refused") {
                reply.status = 401;
            }
            Ok(reply)
        }
    }
    let web = Cached::new(Scoped(Ado::default())).with_clock(clock);
    let identity = get("https://dev.azure.com/contoso/_apis/connectionData");
    let refused = get("https://dev.azure.com/contoso/_apis/refused");
    for _ in 0..3 {
        web.send(&identity).unwrap();
        web.send(&refused).unwrap();
    }
    assert_eq!(count(&web.inner().0.since(0), "connectionData"), 2);
}

#[test]
fn an_idle_refresh_reads_no_work_items() {
    let _turn = turn();
    let web = syncing(None);
    let first = titles(&web);
    let from = web.inner().count();
    assert_eq!(titles(&web), first);
    let urls = web.inner().since(from);
    assert_eq!((count(&urls, "workitemrevisions"), count(&urls, "wiql"), count(&urls, "workitemsbatch")), (4, 0, 0), "{urls:?}");
}

#[test]
fn a_change_is_read_alone_and_matches_a_full_read() {
    let _turn = turn();
    let web = syncing(None);
    titles(&web);
    titles(&web);
    web.inner().save(7, "Renamed");
    let from = web.inner().count();
    let bytes = web.inner().bytes.load(std::sync::atomic::Ordering::SeqCst);
    let now = titles(&web);
    let urls = web.inner().since(from);
    assert_eq!((count(&urls, "wiql"), count(&urls, "workitemsbatch")), (2, 2), "{urls:?}");
    assert!(web.inner().bytes.load(std::sync::atomic::Ordering::SeqCst) - bytes < 25_000);
    assert_eq!(now, titles(web.inner()));
    assert!(now.contains(&(7, "Renamed".into())));
}

#[test]
fn the_lists_are_asked_again_after_a_quarter_hour_and_items_after_an_hour() {
    let _turn = turn();
    let web = syncing(None);
    titles(&web);
    titles(&web);
    later(16);
    let from = web.inner().count();
    titles(&web);
    let urls = web.inner().since(from);
    assert_eq!((count(&urls, "wiql"), count(&urls, "workitemsbatch")), (4, 0), "{urls:?}");
    later(45);
    let from = web.inner().count();
    titles(&web);
    assert_eq!(count(&web.inner().since(from), "workitemsbatch"), 4);
}

#[test]
fn a_refused_organization_list_is_asked_project_by_project() {
    let _turn = turn();
    struct Narrow(Ado);
    impl Transport for Narrow {
        fn send(&self, request: &HttpRequest) -> Result<xtstack_core::ado_http::client::HttpResponse, String> {
            let mut reply = self.0.send(request)?;
            if request.url.contains("/contoso/_apis/git/pullrequests") {
                reply.status = 401;
            }
            Ok(reply)
        }
    }
    let wide = load_snapshot_with(&Ado::default(), found()).0.pull_requests;
    let web = Narrow(Ado::default());
    let narrow = load_snapshot_with(&web, found()).0.pull_requests;
    // The same ones; rows with equal dates may come in another order.
    let ids = |prs: &[xtstack_core::model::PullRequest]| {
        let mut ids: Vec<u32> = prs.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(ids(&narrow), ids(&wide));
    assert_eq!(wide.len(), 10);
    assert!(count(&web.0.since(0), "/contoso/Alpha/_apis/git/pullrequests") > 0);
}

#[test]
fn removing_an_account_removes_the_kept_items() {
    let folder = std::env::temp_dir().join(format!("xtstack-forget-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("sync.json"), "{}").unwrap();
    xtstack_core::storage::store::Shelf::new(&folder).forget("contoso", "work@example.com").unwrap();
    assert!(!folder.join("sync.json").exists());
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_manual_sync_reads_everything_again_but_not_who_you_are() {
    let _turn = turn();
    let web = syncing(None);
    titles(&web);
    titles(&web);
    web.stale();
    let from = web.inner().count();
    titles(&web);
    let urls = web.inner().since(from);
    assert_eq!((count(&urls, "wiql"), count(&urls, "workitemsbatch"), count(&urls, "connectionData")), (4, 4, 0), "{urls:?}");
}

#[test]
fn a_write_forgets_what_was_read() {
    let _turn = turn();
    let web = syncing(None);
    titles(&web);
    titles(&web);
    let mut write = get("https://dev.azure.com/contoso/_apis/wit/workitems/7?api-version=7.1");
    write.method = Method::Patch;
    web.send(&write).unwrap();
    let from = web.inner().count();
    titles(&web);
    let urls = web.inner().since(from);
    assert_eq!((count(&urls, "wiql"), count(&urls, "workitemsbatch"), count(&urls, "connectionData")), (4, 4, 0), "{urls:?}");
}

#[test]
fn without_the_revisions_every_read_is_a_full_read() {
    let _turn = turn();
    let web = syncing(None);
    *web.inner().no_revisions.lock().unwrap() = Some(403);
    let first = titles(&web);
    web.inner().save(7, "Renamed");
    let from = web.inner().count();
    let now = titles(&web);
    let urls = web.inner().since(from);
    assert_eq!((count(&urls, "workitemrevisions"), count(&urls, "wiql"), count(&urls, "workitemsbatch")), (0, 4, 4), "{urls:?}");
    assert_eq!((first.len(), now.len()), (100, 100));
    assert!(now.contains(&(7, "Renamed".into())));
}

#[test]
fn the_watermark_survives_a_restart_and_goes_with_an_account_change() {
    let _turn = turn();
    let file = std::env::temp_dir().join(format!("xtstack-sync-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let web = syncing(Some(file.clone()));
    titles(&web);
    titles(&web);
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(!saved.contains("tok-") && !saved.contains(&basic("tok-work")));

    let next = syncing(Some(file.clone()));
    next.inner().save(7, "Renamed");
    let now = titles(&next);
    let urls = next.inner().since(0);
    assert_eq!(count(&urls, "continuationToken"), 4, "{urls:?}");
    assert!(now.contains(&(7, "Renamed".into())));
    assert_eq!(count(&urls, "workitemsbatch"), 2, "{urls:?}");
    next.forget();
    assert!(!file.exists());
}

#[test]
fn the_lists_are_given_before_any_thread_is_read() {
    let _turn = turn();
    let web = Ado::default();
    let shown = std::cell::RefCell::new(Vec::new());
    let early = |lists: xtstack_core::model::Snapshot| shown.borrow_mut().push((lists, count(&web.since(0), "/threads")));
    let (full, errors) = load_snapshot_early(&web, found(), Some(&early));
    assert!(errors.is_empty(), "{errors:?}");
    let shown = shown.into_inner();
    let [(lists, 0)] = shown.as_slice() else { panic!("{} early lists", shown.len()) };
    assert_eq!(lists.work_items, full.work_items);
    assert_eq!(lists.pull_requests.iter().map(|p| p.id).collect::<Vec<_>>(), full.pull_requests.iter().map(|p| p.id).collect::<Vec<_>>());
    assert!(count(&web.since(0), "/threads") > 0);
}
