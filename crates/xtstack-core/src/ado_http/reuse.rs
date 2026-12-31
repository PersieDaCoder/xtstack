//! Sends a read to Azure DevOps once when several parts of the app ask for the same thing.
//!
//! Identical reads that overlap, or follow each other within [`SHARED`], get one reply. Replies
//! that rarely change stay for [`SLOW`]. A file at a commit never changes, so it stays until the
//! memory limit. A write, [`Transport::forget`] or a refused credential drops the rest.

use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use crate::ado_http::cache::Cache;
use crate::ado_http::client::{HttpRequest, HttpResponse, Method, Transport};
use crate::ado_http::memo::Memo;

/// How long a reply also answers the same question from another part of the app.
pub const SHARED: Duration = Duration::from_secs(10);

/// How long the identity, the projects, the work item types and the current sprint stay.
pub const SLOW: Duration = Duration::from_secs(10 * 60);

const FILES_LIMIT: usize = 32 * 1024 * 1024;
const REPLY_LIMIT: usize = 4 * 1024 * 1024;

/// Method, URL, body, size limit, a keyed hash of the credential (so no PAT is kept here) and the
/// wanted type of reply.
type Key = (u8, String, Vec<u8>, u64, u64, String);

type Clock = Box<dyn Fn() -> Duration + Send + Sync>;

/// The answer of a read that is on its way, for those who ask the same meanwhile.
type Landing = Arc<OnceLock<Result<HttpResponse, String>>>;

#[derive(Default)]
struct State {
    /// Goes up with every write, so that a reply from before it is never used after it.
    age: u64,
    replies: HashMap<Key, (Duration, Arc<HttpResponse>)>,
    files: HashMap<Key, Arc<HttpResponse>>,
    file_order: VecDeque<Key>,
    file_bytes: usize,
    flying: HashMap<(u64, Key), Landing>,
}

impl State {
    fn forget(&mut self) {
        self.age += 1;
        self.replies.clear();
    }

    fn keep_file(&mut self, key: Key, reply: Arc<HttpResponse>) {
        let size = reply.body.len();
        if size > REPLY_LIMIT || self.files.contains_key(&key) {
            return;
        }
        while self.file_bytes + size > FILES_LIMIT {
            let Some(old) = self.file_order.pop_front() else { break };
            self.file_bytes -= self.files.remove(&old).map_or(0, |r| r.body.len());
        }
        self.file_bytes += size;
        self.file_order.push_back(key.clone());
        self.files.insert(key, reply);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Write,
    Other,
    Read(Duration),
    File,
}

fn kind(request: &HttpRequest) -> Kind {
    if request.is_foreign() {
        return Kind::Other;
    }
    let path = request.url.split('?').next().unwrap_or_default();
    let read = match request.method {
        Method::Get => true,
        Method::Post => path.ends_with("/_apis/wit/wiql") || path.ends_with("/_apis/wit/workitemsbatch") || path.contains("/_apis/search/"),
        _ => false,
    };
    if !read {
        return Kind::Write;
    }
    // The caller looks for changes, so a kept reply has no use.
    if request.headers.iter().any(|(name, value)| name == "Cache-Control" && value == "no-cache") {
        return Kind::Other;
    }
    let Some((_, api)) = path.split_once("/_apis/") else { return Kind::Other };
    if api.starts_with("git/") && api.contains("/blobs/") {
        return Kind::File;
    }
    let slow = api == "connectionData"
        || api == "projects"
        || api == "wit/workitemtypes"
        || api.starts_with("wit/workitemtypes/")
        || api == "work/teamsettings/iterations" && request.url.contains("$timeframe=current");
    Kind::Read(if slow { SLOW } else { SHARED })
}

pub struct Reuse<T> {
    inner: T,
    clock: Clock,
    hasher: RandomState,
    state: Mutex<State>,
}

/// Gives the waiting callers the answer, also when the transport below panics.
struct Flight<'a, T> {
    reuse: &'a Reuse<T>,
    key: (u64, Key),
    landing: Landing,
    reply: Option<Result<HttpResponse, String>>,
}

impl<T> Drop for Flight<'_, T> {
    fn drop(&mut self) {
        self.reuse.lock().flying.remove(&self.key);
        let _ = self.landing.set(self.reply.take().unwrap_or_else(|| Err("the read was interrupted".into())));
    }
}

/// Azure DevOps can answer a PAT that it does not accept with 200 and an anonymous identity.
fn anonymous(request: &HttpRequest, reply: &HttpResponse) -> bool {
    let holds = |needle: &[u8]| reply.body.windows(needle.len()).any(|w| w == needle);
    request.url.contains("/_apis/connectionData") && (holds(b"\"aaaaaaaa-aaaa") || holds(b"\"Anonymous\""))
}

impl<T> Reuse<T> {
    pub fn new(inner: T) -> Self {
        let start = Instant::now();
        Self::with_clock(inner, move || start.elapsed())
    }

    /// With another clock, for tests and measurements.
    pub fn with_clock(inner: T, clock: impl Fn() -> Duration + Send + Sync + 'static) -> Self {
        Self { inner, clock: Box::new(clock), hasher: RandomState::new(), state: Mutex::default() }
    }

    pub fn inner(&self) -> &T {
        &self.inner
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn key(&self, request: &HttpRequest) -> Key {
        let header = |name: &str| request.headers.iter().find(|h| h.0.eq_ignore_ascii_case(name)).map(|h| h.1.as_str());
        let body = request.body.clone().unwrap_or_default();
        (
            request.method as u8,
            request.url.clone(),
            body,
            request.max_bytes,
            self.hasher.hash_one(header("authorization")),
            header("accept").unwrap_or_default().into(),
        )
    }
}

impl<T: Transport> Transport for Reuse<T> {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        let kind = kind(request);
        match kind {
            Kind::Other => return self.inner.send(request),
            Kind::Write => {
                self.lock().forget();
                let reply = self.inner.send(request);
                // Reads that ran while the write ran can hold the old values.
                self.lock().forget();
                return reply;
            }
            Kind::Read(_) | Kind::File => {}
        }
        let key = self.key(request);
        let mut state = self.lock();
        let kept = match kind {
            Kind::File => state.files.get(&key),
            _ => state.replies.get(&key).filter(|(until, _)| (self.clock)() < *until).map(|(_, reply)| reply),
        };
        if let Some(reply) = kept {
            return Ok((**reply).clone());
        }
        let age = state.age;
        let flying = (age, key.clone());
        if let Some(landing) = state.flying.get(&flying).cloned() {
            drop(state);
            return landing.wait().clone();
        }
        let landing = Landing::default();
        state.flying.insert(flying.clone(), landing.clone());
        drop(state);
        let mut flight = Flight { reuse: self, key: flying, landing, reply: None };
        let reply = self.inner.send(request);
        if let Ok(reply) = &reply {
            let mut state = self.lock();
            let signed_out =
                matches!(reply.status, 203 | 300..=399 | 401) || reply.content_type.starts_with("text/html") || anonymous(request, reply);
            if signed_out {
                let who = key.4;
                state.replies.retain(|k, _| k.4 != who);
            } else if reply.status == 200 && !reply.too_large && state.age == age {
                // A wait that Azure DevOps asked for was for this send only.
                let kept = Arc::new(HttpResponse { retry_after: None, ..reply.clone() });
                match kind {
                    Kind::File => state.keep_file(key, kept),
                    Kind::Read(life) if kept.body.len() <= REPLY_LIMIT => {
                        let now = (self.clock)();
                        state.replies.retain(|_, (until, _)| now < *until);
                        state.replies.insert(key, (now + life, kept));
                    }
                    _ => {}
                }
            }
        }
        flight.reply = Some(reply.clone());
        reply
    }

    fn pause(&self, duration: Duration) {
        self.inner.pause(duration);
    }

    fn memo(&self) -> Option<&Memo> {
        self.inner.memo()
    }

    fn cache(&self) -> Option<&Cache> {
        self.inner.cache()
    }

    fn forget(&self) {
        self.lock().forget();
        self.inner.forget();
    }

    fn stale(&self) {
        self.lock().forget();
        self.inner.stale();
    }
}
