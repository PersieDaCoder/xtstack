use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use xtstack_ui::app::{App, Mode};

#[test]
fn a_read_that_the_user_asks_for_drops_what_is_kept() {
    let dropped = Arc::new(AtomicUsize::new(0));
    let count = dropped.clone();
    let mut app = App::empty(Mode::Live);
    app.loading = false;
    app.refresher = Some(Arc::new(|| {}));
    app.fresh = Some(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    }));
    app.read_home();
    assert_eq!(dropped.load(Ordering::SeqCst), 1);
    app.refreshing = false;
    app.refresh();
    assert!(dropped.load(Ordering::SeqCst) > 1);
}
