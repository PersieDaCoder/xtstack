#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod gui_channel;
mod hub;

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::SystemTime;

use rune::{App, CloseResponse, QuitResponse, Titlebar, WindowBackdrop};
use xtstack_core::accounts::account_desk::Desk;
use xtstack_core::ado_http::cache::Cached;
use xtstack_core::ado_http::client::UreqTransport;
use xtstack_core::ado_http::reuse::Reuse;
use xtstack_core::storage::store::Shelf;
use xtstack_ui::app::{App as State, Mode, Screen};

use hub::{Hub, Post, clicked, keep_house};
use xtstack_platform::{Folders, Keychain, keychain_smoke};

const APP_ID: &str = "dev.xtstack.app";

const LIVE_BY_DEFAULT: bool = !cfg!(debug_assertions);

const HELP: &str = "xtstack-gui [--demo | --live | --paths | --keychain-smoke]
  --demo            invented data, no network (default in a debug build)
  --live            data from your accounts (default in a release build)
  --paths           print the folders of the app
  --keychain-smoke  write, read and delete a dummy secret in the credential store of the system";

/// The app draws its own title band. macOS blurs the desktop behind the sidebar, Windows 11 uses
/// Mica, and Linux keeps an opaque window with the plain gradient.
fn framed(app: App<State>) -> App<State> {
    let app =
        app.titlebar(Titlebar::new(xtstack_ui::TOP_H).traffic_lights(16.0, 17.0)).transparent(cfg!(any(target_os = "macos", windows)));
    if cfg!(windows) { app.window_backdrop(WindowBackdrop::Mica) } else { app }
}

fn asks_first(app: App<State>) -> App<State> {
    app.on_quit_request(|s, _| if s.may_leave() { QuitResponse::Quit } else { QuitResponse::Defer })
        .on_close_request(|s, _| if s.may_leave() { CloseResponse::Close } else { CloseResponse::Defer })
}

fn stamp() -> String {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let t = rune::LocalTime::at(now.as_millis() as _);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute)
}

fn run_live() -> ExitCode {
    let Some(Folders { config: folder, data, old_pats: old_file }) = Folders::find() else {
        eprintln!("xtstack: the home folder is not known");
        return ExitCode::FAILURE;
    };
    if !cfg!(debug_assertions) && !rune::single_instance(APP_ID) {
        return ExitCode::SUCCESS;
    }
    if let Err(error) = rune_notify::register(&rune_notify::Identity::new(APP_ID, "XTStack")) {
        eprintln!("xtstack: notifications are off: {error}");
    }
    let vault = Arc::new(Keychain);
    let mut web = Cached::new(UreqTransport::new(true));
    // Off unless asked for: the reporting revisions are not yet proven against a real organization.
    if std::env::var_os("XTSTACK_SYNC").is_some_and(|v| v == "1") {
        web = web.syncing(Some(data.join("sync.json")));
    }
    let desk = Arc::new(Desk::new(Arc::new(Reuse::new(web)), vault, &folder, Some(old_file), stamp));
    let app = asks_first(framed(App::new(xtstack_ui::spec(|| State::empty(Mode::Live)))));
    let handle = app.handle();
    let front = handle.clone();
    let handle_front = handle.clone();
    let post: Post = Arc::new(move |change| handle.update(change));
    let shelf = Arc::new(Shelf::new(&data));
    let (chores, work) = channel();
    let (house, teller) = (shelf.clone(), post.clone());
    std::thread::spawn(move || keep_house(&house, &teller, work));
    let hub = Hub {
        desk,
        shelf,
        queries: folder.join("queries.json"),
        data,
        post,
        spawn: |name, work| drop(rune::task::spawn(name, work)),
        chores,
    };
    let clicks = hub.post.clone();
    rune_notify::on_click(move |click| {
        if let Some((target, thread)) = clicked(&click) {
            match click.activation_token() {
                Some(token) => front.activate(token),
                None => front.focus(),
            }
            clicks(Box::new(move |s, tx| s.open_event(&target, thread, tx)));
        }
    });
    let raise = handle_front.clone();
    gui_channel::listen(&hub.data, false, hub.post.clone(), Arc::new(move || raise.focus()));
    app.on_ready(move |_| {
        let ready = hub.clone();
        (hub.post)(Box::new(move |s, tx| ready.install(s, tx)));
    })
    .run();
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let has = |flag: &str| std::env::args().skip(1).any(|a| a == flag);
    if has("--help") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if has("--keychain-smoke") {
        return match keychain_smoke() {
            Ok(()) => {
                println!("keychain smoke: ok");
                ExitCode::SUCCESS
            }
            Err(error) => {
                println!("keychain smoke: fail: {error}");
                ExitCode::FAILURE
            }
        };
    }
    if has("--paths") {
        let Some(folders) = Folders::find() else {
            eprintln!("xtstack: the home folder is not known");
            return ExitCode::FAILURE;
        };
        println!("config  {}\ndata    {}", folders.config.display(), folders.data.display());
        return ExitCode::SUCCESS;
    }
    rune::set_app_id(APP_ID);
    // Listing the installed fonts can take a moment; do it before Settings asks for them.
    std::thread::spawn(|| {
        xtstack_ui::theme::font_options();
    });
    #[cfg(target_os = "linux")]
    let _ = rune::set_app_icon(include_bytes!("../../../packaging/icon/xtstack-256.png").as_slice());
    if has("--live") || (LIVE_BY_DEFAULT && !has("--demo")) {
        return run_live();
    }
    let app = asks_first(framed(App::new(xtstack_ui::spec(State::demo))));
    let handle = app.handle();
    let staged = has("--scene");
    if let Some(folders) = Folders::find() {
        let (raise, asked) = (handle.clone(), handle.clone());
        gui_channel::listen(&folders.data, true, Arc::new(move |change| asked.update(change)), Arc::new(move || raise.focus()));
    }
    app.on_ready(move |_| {
        if !staged {
            handle.update(|s: &mut State, tx| {
                xtstack_ui::demo::demo_services::add(s, false);
                s.show(Screen::Home, tx);
            });
        }
    })
    .run();
    ExitCode::SUCCESS
}
