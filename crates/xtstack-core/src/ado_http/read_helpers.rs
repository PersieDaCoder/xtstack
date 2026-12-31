use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::Value;

use crate::accounts::account_book::Place;
use crate::accounts::session::Session;
use crate::ado_http::client::{AdoError, ErrorKind};

pub(crate) const PAGE: usize = 200;
pub(crate) const PAGES: usize = 5;

/// Azure DevOps answers in about 200 ms however small the read is, so the lists wait for round trips, not for data.
pub(crate) const WIDTH: usize = 24;

pub(crate) const PROJECTS_KEPT: Duration = Duration::from_secs(10 * 60);
pub(crate) const KINDS_KEPT: Duration = Duration::from_secs(60 * 60);
pub(crate) const WORK: &str = "Work Items (read)";
pub(crate) const CODE: &str = "Code (read)";
pub(crate) const ANY: &str = "Identity (read)";

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_files: usize,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_files: 300, max_file_bytes: 512 * 1024, max_total_bytes: 20 * 1024 * 1024 }
    }
}

pub(crate) fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::with_capacity(items.len()));
    std::thread::scope(|scope| {
        for _ in 0..WIDTH.min(items.len()) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(index) else { break };
                    let result = f(item);
                    done.lock().unwrap_or_else(|e| e.into_inner()).push((index, result));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    done.sort_by_key(|entry| entry.0);
    done.into_iter().map(|entry| entry.1).collect()
}

pub(crate) fn text(value: &Value, path: &str) -> String {
    value.pointer(path).and_then(Value::as_str).unwrap_or_default().to_string()
}

pub(crate) fn number(value: &Value, path: &str) -> Option<u32> {
    value.pointer(path).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

pub(crate) fn list<'v>(value: &'v Value, key: &str) -> &'v [Value] {
    value.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

pub(crate) fn is_routed(routes: &[Place], session: &Session, code: bool) -> bool {
    let Some(place) = routes.iter().find(|p| p.is(&session.connection.org, &session.connection.project)) else { return true };
    let account = if code { &place.code } else { &place.work };
    account.as_ref().is_some_and(|a| a.eq_ignore_ascii_case(&session.identity.sign_in_name))
}

pub(crate) fn is_expected(error: &AdoError) -> bool {
    matches!(error.kind, ErrorKind::Unauthorized | ErrorKind::Forbidden | ErrorKind::NotFound)
}

pub(crate) fn is_refused(error: &AdoError) -> bool {
    is_expected(error) || error.kind == ErrorKind::NotSignedIn
}
