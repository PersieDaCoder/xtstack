#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod folders;
mod hub;

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::SystemTime;

use xtstack_core::accounts::{Desk, Vault};
use xtstack_core::client::UreqTransport;
use xtstack_core::credentials::Secret;
use xtstack_core::store::Shelf;
use xtstack_ui::app::{App as State, Mode, Screen};
use rune::{App, Chrome, CloseResponse, QuitResponse};
use rune::credentials::{CredentialError, Credentials};

use folders::Folders;
use hub::{Hub, Post, clicked, keep_house};

const APP_ID: &str = "dev.xtstack.app";

const LIVE_BY_DEFAULT: bool = !cfg!(debug_assertions);

const WINDOW: Chrome = Chrome { full_size_content: false, ..Chrome::DEFAULT };

const HELP: &str = "xtstack [--demo | --live | --paths | --keychain-smoke]
  --demo            invented data, no network (default in a debug build)
  --live            data from Azure DevOps (default in a release build)
  --paths           print the folders of the app
  --keychain-smoke  write, read and delete a dummy secret in the credential store of the system";

const STORE_HINT: &str = if cfg!(target_os = "linux") {
    "no Secret Service is running. Install and start GNOME Keyring or KWallet, then try again"
} else {
    "this system has no credential store"
};

const SERVICE: &str = "dev.xtstack.pat";

struct Keychain {
    store: Credentials,
}

fn store_error(error: CredentialError) -> String {
    match error {
        CredentialError::Unsupported => STORE_HINT.to_owned(),
        other => other.to_string(),
    }
}

impl Vault for Keychain {
    fn read(&self, name: &str) -> Result<Option<Secret>, String> {
        let found = self.store.read_account(SERVICE, name).map_err(store_error)?;
        let text = found.map(|c| String::from_utf8(c.secret().to_vec()).map(Secret::new)).transpose();
        text.map_err(|_| "the saved PAT is not text".to_owned())
    }

    fn write(&self, name: &str, secret: &Secret) -> Result<(), String> {
        self.store.write_account(SERVICE, name, secret.expose().as_bytes()).map_err(store_error)
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        self.store.delete_account(SERVICE, name).map(|_| ()).map_err(store_error)
    }
}

fn keychain_smoke() -> Result<(), String> {
    const SERVICE: &str = "dev.xtstack.smoke";
    const ACCOUNT: &str = "dummy";
    const DUMMY: &[u8] = b"dummy-not-a-token";
    let store = Credentials::system();
    if !store.is_persistent() {
        return Err("the store is not the credential store of the system".into());
    }
    let step = |name: &str, error: &CredentialError| format!("{name}: {}", store_error(error.clone()));
    store.write_account(SERVICE, ACCOUNT, DUMMY).map_err(|e| step("write", &e))?;
    println!("write ok");
    let read = store.read_account(SERVICE, ACCOUNT).map_err(|e| step("read", &e));
    let same = read.as_ref().is_ok_and(|found| found.as_ref().is_some_and(|c| c.secret() == DUMMY));
    println!("read {}", if same { "ok" } else { "fail" });
    let gone = store.delete_account(SERVICE, ACCOUNT).map_err(|e| step("delete", &e))?;
    println!("delete {}", if gone { "ok" } else { "fail" });
    let left = store.read_account(SERVICE, ACCOUNT).map_err(|e| step("read after delete", &e))?;
    println!("read after delete {}", if left.is_none() { "ok, nothing left" } else { "fail" });
    read?;
    if same && gone && left.is_none() { Ok(()) } else { Err("a step did not return the expected value".into()) }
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
    let vault = Arc::new(Keychain { store: Credentials::system() });
    let desk = Arc::new(Desk::new(Arc::new(UreqTransport::new(true)), vault, &folder, Some(old_file), stamp));
    let app = asks_first(App::new(xtstack_ui::spec(|| State::empty(Mode::Live))).chrome(WINDOW));
    let handle = app.handle();
    let front = handle.clone();
    let post: Post = Arc::new(move |change| handle.update(change));
    let shelf = Arc::new(Shelf::new(&data));
    let (chores, work) = channel();
    let (house, teller) = (shelf.clone(), post.clone());
    std::thread::spawn(move || keep_house(&house, &teller, work));
    let hub = Hub { desk, shelf, queries: folder.join("queries.json"), post, spawn: |name, work| drop(rune::task::spawn(name, work)), chores };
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
    #[cfg(target_os = "linux")]
    let _ = rune::set_app_icon(include_bytes!("../../../packaging/icon/xtstack-256.png").as_slice());
    if has("--live") || (LIVE_BY_DEFAULT && !has("--demo")) {
        return run_live();
    }
    let app = asks_first(App::new(xtstack_ui::spec(State::demo)).chrome(WINDOW));
    let handle = app.handle();
    let staged = has("--scene");
    app.on_ready(move |_| {
        if !staged {
            handle.update(|s: &mut State, tx| s.show(Screen::Home, tx));
        }
    })
    .run();
    ExitCode::SUCCESS
}
