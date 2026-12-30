use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use xtstack_core::model::PrStatus;
use xtstack_ui::app::{App, Keep};

#[test]
fn early_lists_keep_the_known_threads_and_the_refresh_goes_on() {
    let mut app = App::demo();
    let saved = Arc::new(AtomicUsize::new(0));
    let count = saved.clone();
    app.dash.keeper = Some(Arc::new(move |what| {
        if matches!(what, Keep::Snapshot(..)) {
            count.fetch_add(1, Ordering::SeqCst);
        }
    }));
    let full = xtstack_ui::demo::snapshot();
    let known: Vec<_> = app.prs.iter().map(|p| (p.id, p.open_threads, p.updated.clone())).collect();
    let mut lists = full.clone();
    for pr in lists.pull_requests.iter_mut().filter(|p| p.status == PrStatus::Active) {
        (pr.open_threads, pr.threads_loaded) = (0, false);
        pr.updated.clone_from(&pr.created);
    }
    app.refreshing = true;
    app.receive_early(lists);
    assert!(app.refreshing && !app.loading);
    assert!(app.prs.iter().all(|p| p.threads_loaded));
    assert_eq!(app.prs.iter().map(|p| (p.id, p.open_threads, p.updated.clone())).collect::<Vec<_>>(), known);
    assert_eq!(saved.load(Ordering::SeqCst), 0);
    app.receive(full);
    assert!(!app.refreshing);
    assert_eq!(saved.load(Ordering::SeqCst), 1);
}
