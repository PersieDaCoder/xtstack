//! The local channel between `xtstack gui` and the running app: a Unix socket on macOS and Linux,
//! a named pipe on Windows. Only the same user on the same computer can use it.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// No request or reply is near this size; a longer line is not from `xtstack`.
const LONGEST: u64 = 1024 * 1024;

pub type Answer = Arc<dyn Fn(&str) -> String + Send + Sync>;

/// Where one app listens. The live app and the demo have different addresses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address(PathBuf);

impl Address {
    pub fn new(data: &Path, demo: bool) -> Address {
        Address(sys::place(data, if demo { "gui-demo" } else { "gui" }))
    }
}

fn read_line(from: impl Read) -> io::Result<String> {
    let mut line = String::new();
    BufReader::new(from.take(LONGEST)).read_line(&mut line)?;
    if !line.ends_with('\n') {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the message is not complete"));
    }
    line.pop();
    Ok(line)
}

fn write_line(mut to: impl Write, line: &str) -> io::Result<()> {
    to.write_all(format!("{line}\n").as_bytes())?;
    to.flush()
}

/// Sends one line and returns the reply. `NotFound` or `ConnectionRefused`: no app listens there.
pub fn call(at: &Address, line: &str, patience: Duration) -> io::Result<String> {
    let stream = sys::connect(&at.0, patience)?;
    write_line(&stream, line)?;
    read_line(&stream)
}

/// True when an app listens there.
pub fn is_live(at: &Address) -> bool {
    sys::is_live(&at.0)
}

/// Listens on a thread of its own. Fails when another app has the address: that app keeps it.
pub fn serve(at: &Address, answer: Answer) -> io::Result<()> {
    let listener = sys::Listener::bind(&at.0)?;
    std::thread::Builder::new().name("xtstack-gui-channel".into()).spawn(move || {
        loop {
            let Ok(stream) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            let answer = answer.clone();
            // A caller that says nothing must not hold up the next one.
            let _ = std::thread::Builder::new().name("xtstack-gui-call".into()).spawn(move || {
                if let Ok(line) = read_line(&stream) {
                    let _ = write_line(&stream, &answer(&line));
                    sys::finish(&stream);
                }
            });
        }
    })?;
    Ok(())
}

#[cfg(unix)]
mod sys {
    use std::io;
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    pub fn place(data: &Path, name: &str) -> PathBuf {
        data.join(format!("{name}.sock"))
    }

    pub fn connect(at: &Path, patience: Duration) -> io::Result<UnixStream> {
        let stream = UnixStream::connect(at)?;
        stream.set_read_timeout(Some(patience))?;
        stream.set_write_timeout(Some(patience))?;
        Ok(stream)
    }

    pub fn is_live(at: &Path) -> bool {
        UnixStream::connect(at).is_ok()
    }

    pub fn finish(_: &UnixStream) {}

    pub struct Listener(UnixListener);

    impl Listener {
        pub fn bind(at: &Path) -> io::Result<Listener> {
            if is_live(at) {
                return Err(io::Error::new(io::ErrorKind::AddrInUse, "another XTStack listens there"));
            }
            if let Some(folder) = at.parent() {
                std::fs::create_dir_all(folder)?;
            }
            // An app that stopped leaves its socket file. Remove a socket only, never another file.
            if std::fs::symlink_metadata(at).is_ok_and(|m| m.file_type().is_socket()) {
                std::fs::remove_file(at)?;
            }
            let listener = UnixListener::bind(at)?;
            std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o600))?;
            Ok(Listener(listener))
        }

        pub fn accept(&self) -> io::Result<UnixStream> {
            let (stream, _) = self.0.accept()?;
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            stream.set_write_timeout(Some(Duration::from_secs(5)))?;
            Ok(stream)
        }
    }
}

#[cfg(windows)]
mod sys {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
        PIPE_WAIT, WaitNamedPipeW,
    };

    /// Pipes have no folders, so the name carries a hash of the data folder of the user.
    pub fn place(data: &Path, name: &str) -> PathBuf {
        let folder = data.to_string_lossy().to_lowercase();
        let hash = folder.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        PathBuf::from(format!(r"\\.\pipe\xtstack-{name}-{hash:016x}"))
    }

    fn wide(at: &Path) -> Vec<u16> {
        at.as_os_str().encode_wide().chain([0]).collect()
    }

    pub fn connect(at: &Path, patience: Duration) -> io::Result<File> {
        let end = Instant::now() + patience;
        loop {
            match OpenOptions::new().read(true).write(true).open(at) {
                Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && Instant::now() < end => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                done => return done,
            }
        }
    }

    pub fn is_live(at: &Path) -> bool {
        // Waits for a free instance without taking it. Only a missing pipe means that no app listens.
        let free = unsafe { WaitNamedPipeW(wide(at).as_ptr(), 1) } != 0;
        free || io::Error::last_os_error().kind() != io::ErrorKind::NotFound
    }

    /// Closing a pipe drops what the caller has not read yet.
    pub fn finish(stream: &File) {
        unsafe { FlushFileBuffers(stream.as_raw_handle() as HANDLE) };
    }

    pub struct Listener {
        at: Vec<u16>,
        next: Mutex<Option<File>>,
    }

    impl Listener {
        pub fn bind(at: &Path) -> io::Result<Listener> {
            let at = wide(at);
            let first = open(&at, true)?;
            Ok(Listener { at, next: Mutex::new(Some(first)) })
        }

        pub fn accept(&self) -> io::Result<File> {
            let mut next = self.next.lock().unwrap_or_else(|e| e.into_inner());
            let pipe = match next.take() {
                Some(pipe) => pipe,
                None => open(&self.at, false)?,
            };
            let joined = unsafe { ConnectNamedPipe(pipe.as_raw_handle() as HANDLE, std::ptr::null_mut()) } != 0;
            if !joined {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(ERROR_PIPE_CONNECTED as i32) {
                    return Err(error);
                }
            }
            // The next caller finds an open instance while this one is served.
            *next = open(&self.at, false).ok();
            Ok(pipe)
        }
    }

    fn open(at: &[u16], first: bool) -> io::Result<File> {
        let mode = PIPE_ACCESS_DUPLEX | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
        let kind = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        // No security attributes: the default lets only this user, administrators and the system write.
        let pipe = unsafe { CreateNamedPipeW(at.as_ptr(), mode, kind, PIPE_UNLIMITED_INSTANCES, 65536, 65536, 0, std::ptr::null()) };
        if pipe == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { File::from_raw_handle(pipe as _) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOON: Duration = Duration::from_secs(5);

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("xt-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn says(word: &'static str) -> Answer {
        Arc::new(move |line| format!("{word} {line}"))
    }

    #[test]
    fn a_line_goes_out_and_a_reply_comes_back() {
        let at = Address::new(&folder("reply"), false);
        assert!(call(&at, "early", SOON).is_err());
        assert!(!is_live(&at));
        serve(&at, says("got")).unwrap();
        assert!(is_live(&at));
        for word in ["one", "two", "three"] {
            assert_eq!(call(&at, word, SOON).unwrap(), format!("got {word}"));
        }
    }

    #[test]
    fn a_long_reply_arrives_whole() {
        let at = Address::new(&folder("long"), false);
        serve(&at, Arc::new(|_: &str| "x".repeat(400_000))).unwrap();
        assert_eq!(call(&at, "more", SOON).unwrap().len(), 400_000);
    }

    #[test]
    fn a_second_app_does_not_take_over_and_the_demo_is_separate() {
        let data = folder("second");
        let live = Address::new(&data, false);
        let demo = Address::new(&data, true);
        serve(&live, says("first")).unwrap();
        assert!(serve(&live, says("second")).is_err());
        assert!(!is_live(&demo));
        serve(&demo, says("demo")).unwrap();
        assert_eq!(call(&live, "a", SOON).unwrap(), "first a");
        assert_eq!(call(&demo, "a", SOON).unwrap(), "demo a");
    }

    #[cfg(unix)]
    #[test]
    fn a_dead_socket_is_replaced_and_only_the_user_can_open_the_new_one() {
        use std::os::unix::fs::PermissionsExt;
        let data = folder("dead");
        drop(std::os::unix::net::UnixListener::bind(data.join("gui.sock")).unwrap());
        let at = Address::new(&data, false);
        assert!(!is_live(&at));
        serve(&at, says("new")).unwrap();
        assert_eq!(call(&at, "a", SOON).unwrap(), "new a");
        assert_eq!(std::fs::metadata(data.join("gui.sock")).unwrap().permissions().mode() & 0o777, 0o600);
    }
}
