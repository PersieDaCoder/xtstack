//! Times the app on the saved lists of this computer. No network. Prints times and counts only.
use rune::{Env, Runtime};
use std::time::Instant;
use xtstack_core::storage::store::Shelf;
use xtstack_platform::folders::Folders;
use xtstack_ui::app::{App, Mode, Screen, Stored};

fn main() {
    let shelf = Shelf::new(&Folders::find().expect("folders").data);
    let time = |name: &str, work: &mut dyn FnMut()| {
        let mut all: Vec<f64> = (0..5)
            .map(|_| {
                let at = Instant::now();
                work();
                at.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        let first = all[0];
        all.sort_by(f64::total_cmp);
        println!("{name:34} first {first:7.1} ms, median {:7.1} ms", all[2]);
    };
    time("read saved state", &mut || drop(Stored::read(&shelf)));
    let stored = Stored::read(&shelf);
    let snapshot = stored.snapshot.clone().expect("saved lists").snapshot;
    println!("{} items, {} PRs, home {}", snapshot.work_items.len(), snapshot.pull_requests.len(), stored.home.is_some());
    let mut rt = Runtime::new(App::empty(Mode::Live), xtstack_ui::view, xtstack_ui::SIZE, Env::new(true, 1.0));
    rt.update(|s, _| s.restore(stored));
    for screen in [Screen::Home, Screen::Work, Screen::PrList, Screen::Sprint] {
        rt.update(|s, tx| s.show(screen, tx));
        time(&format!("frame {screen:?}"), &mut || {
            rt.update(|_, _| {});
            rt.frame(0.016);
        });
    }
    time("receive lists", &mut || {
        let next = snapshot.clone();
        rt.update(|s, _| s.receive(next));
    });
    if let Some(home) = rt.state.dash.data.clone() {
        time("clone home for a poll", &mut || drop(home.clone()));
    }
    time("frame after receive", &mut || {
        rt.update(|_, _| {});
        rt.frame(0.016);
    });
}
