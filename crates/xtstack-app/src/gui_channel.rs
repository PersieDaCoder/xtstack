//! Answers `xtstack gui`. A caller waits on its own thread; every act runs on the window's thread,
//! in the order it arrives there.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use rune::Tx;
use xtstack_core::shell::gui_protocol::{Ask, Reply, View, WAIT_SECS};
use xtstack_platform::channel::{self as line, Address};
use xtstack_ui::app::App as State;

use crate::hub::Post;

/// Brings the window to the front.
pub type Front = Arc<dyn Fn() + Send + Sync>;

const LOOK: Duration = Duration::from_millis(60);
/// A window that does not take a change in this time hangs, or closes.
const HANG: Duration = Duration::from_secs(5);

fn on_window<T: Send + 'static>(post: &Post, work: impl FnOnce(&mut State, &mut Tx) -> T + Send + 'static) -> Result<T, String> {
    let (tell, told) = channel();
    post(Box::new(move |s, tx| {
        let _ = tell.send(work(s, tx));
    }));
    told.recv_timeout(HANG).map_err(|_| "XTStack does not answer. Look at its window.".to_owned())
}

fn obey(ask: Ask, post: &Post, front: &Front) -> Result<View, String> {
    let end = Instant::now() + Duration::from_secs(WAIT_SECS);
    let late = || !ask.wait || Instant::now() >= end;
    loop {
        let (act, now) = (ask.act.clone(), late());
        let done = on_window(post, move |s, tx| (now || s.agent_ready(&act)).then(|| s.obey(&act, tx)))?;
        match done {
            Some(done) => break done?,
            None => std::thread::sleep(LOOK),
        }
    }
    if ask.focus {
        front();
    }
    loop {
        let view = on_window(post, |s, tx| {
            s.tick_agent(tx);
            s.agent_reply()
        })??;
        if !view.loading || late() {
            return Ok(view);
        }
        std::thread::sleep(LOOK);
    }
}

pub fn answer(asked: &str, post: &Post, front: &Front) -> String {
    let reply = match serde_json::from_str::<Ask>(asked) {
        Ok(ask) => obey(ask, post, front).map_or_else(Reply::Error, |view| Reply::Ok(Box::new(view))),
        Err(_) => Reply::Error("This XTStack does not know the command. Use the same version of xtstack and the app.".into()),
    };
    serde_json::to_string(&reply).unwrap_or_default()
}

pub fn listen(data: &Path, demo: bool, post: Post, front: Front) {
    let at = Address::new(data, demo);
    if let Err(error) = line::serve(&at, Arc::new(move |asked: &str| answer(asked, &post, &front))) {
        eprintln!("xtstack: agents cannot reach this window: {error}");
    }
}
