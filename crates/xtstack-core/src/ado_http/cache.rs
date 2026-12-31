//! In-memory reuse of answers that do not need to be asked again, and the state of the incremental work item sync.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ado_http::client::{HttpRequest, HttpResponse, Method, READ_ONLY_POSTS, Transport};
use crate::ado_http::memo::Memo;

const MINUTE: i64 = 60_000;
const IDENTITY: i64 = 60 * MINUTE;
const TYPES: i64 = 60 * MINUTE;
const PROJECTS: i64 = 10 * MINUTE;

/// A list of ids is asked again after this, also when no change was reported.
const LIST: i64 = 15 * MINUTE;

/// A work item is read again after this: renamed areas and iterations make no new revision.
const ITEM: i64 = 60 * MINUTE;

const BLOB_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
struct Mark {
    token: String,
    version: u64,
}

#[derive(Clone, Serialize, Deserialize)]
struct Listed {
    ids: Vec<u64>,
    version: u64,
    at: i64,
}

#[derive(Clone, Serialize, Deserialize)]
struct Item {
    value: Value,
    at: i64,
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    version: u64,
    marks: BTreeMap<String, Mark>,
    lists: BTreeMap<String, Listed>,
    items: BTreeMap<String, BTreeMap<u64, Item>>,
}

/// Who asked, and for what. The PAT itself is not kept, only a keyed hash of its header.
type Asked = (u64, String);

#[derive(Default)]
struct State {
    kept: Kept,
    replies: HashMap<Asked, (i64, HttpResponse)>,
    refused: HashSet<Asked>,
    off: HashSet<String>,
    blob_bytes: usize,
    epoch: u64,
    dirty: bool,
}

pub struct Cache {
    hasher: RandomState,
    clock: fn() -> i64,
    sync: bool,
    file: Option<PathBuf>,
    state: Mutex<State>,
}

fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

fn is_blob(url: &str) -> bool {
    url.contains("/blobs/") && url.contains("octetstream")
}

/// How long a reply may be used again. `None` is never.
fn lifetime(url: &str) -> Option<i64> {
    let path = url.split('?').next().unwrap_or(url);
    if path.ends_with("/_apis/connectionData") {
        Some(IDENTITY)
    } else if path.ends_with("/_apis/wit/workitemtypes") {
        Some(TYPES)
    } else if path.ends_with("/_apis/projects") {
        Some(PROJECTS)
    } else {
        is_blob(url).then_some(i64::MAX)
    }
}

fn changes_data(request: &HttpRequest) -> bool {
    let path = request.url.split('?').next().unwrap_or(&request.url);
    let read = request.method == Method::Get
        || request.method == Method::Post && (READ_ONLY_POSTS.iter().any(|end| path.ends_with(end)) || path.contains("/_apis/search/"));
    !read
}

impl Cache {
    fn new() -> Self {
        Self { hasher: RandomState::new(), clock: now, sync: false, file: None, state: Mutex::default() }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn now(&self) -> i64 {
        (self.clock)()
    }

    pub(crate) fn syncs(&self) -> bool {
        self.sync
    }

    /// Drops everything, also the file. Call it when an account or a PAT changes.
    fn clear(&self) {
        let mut state = self.state();
        let epoch = state.epoch + 1;
        let version = state.kept.version;
        *state = State { epoch, ..State::default() };
        state.kept.version = version;
        if let Some(file) = &self.file {
            let _ = std::fs::remove_file(file);
        }
    }

    /// Something was written, or the user asks for the newest: what was read before may be old.
    fn written(&self) {
        let mut state = self.state();
        state.kept.lists.clear();
        state.kept.items.clear();
        // Work item types are megabytes and are not something that a write or a sync changes.
        state
            .replies
            .retain(|(_, url), _| url.contains("/_apis/connectionData") || url.contains("/_apis/wit/workitemtypes?") || is_blob(url));
        state.epoch += 1;
        state.dirty = true;
        drop(state);
        self.save();
    }

    fn reply(&self, asked: &Asked) -> Option<HttpResponse> {
        let now = self.now();
        self.state().replies.get(asked).filter(|(until, _)| now < *until).map(|(_, reply)| reply.clone())
    }

    fn keep_reply(&self, asked: Asked, lifetime: i64, reply: &HttpResponse) {
        let until = self.now().saturating_add(lifetime);
        let mut state = self.state();
        if is_blob(&asked.1) {
            // Counted once per address: a second reader may have kept it meanwhile.
            if state.replies.contains_key(&asked) {
                return;
            }
            if state.blob_bytes + reply.body.len() > BLOB_BYTES {
                state.replies.retain(|(_, url), _| !is_blob(url));
                state.blob_bytes = 0;
            }
            state.blob_bytes += reply.body.len();
        }
        state.replies.insert(asked, (until, reply.clone()));
    }

    /// The PAT was refused. The first refusal of an address drops what that PAT was told before;
    /// an address that is always refused (a missing scope) does not drop it again.
    fn refused(&self, asked: Asked) {
        let mut state = self.state();
        let who = asked.0;
        if state.refused.insert(asked) {
            state.replies.retain(|(by, url), _| *by != who || is_blob(url));
            state.kept.lists.clear();
            state.kept.items.clear();
            state.epoch += 1;
        }
    }

    pub(crate) fn unsupported(&self, key: &str) -> bool {
        self.state().off.contains(key)
    }

    pub(crate) fn mark(&self, key: &str) -> Option<String> {
        self.state().kept.marks.get(key).map(|m| m.token.clone())
    }

    /// Stores the new watermark of a project and forgets the items that changed.
    pub(crate) fn advance(&self, key: &str, org: &str, token: String, changed: &[u64]) -> u64 {
        let mut state = self.state();
        if !changed.is_empty() {
            state.epoch += 1;
            let org = format!("{org}|");
            for (_, items) in state.kept.items.iter_mut().filter(|(k, _)| k.starts_with(&org)) {
                changed.iter().for_each(|id| {
                    items.remove(id);
                });
            }
        }
        let version = match state.kept.marks.get(key) {
            Some(mark) if changed.is_empty() => mark.version,
            _ => {
                state.kept.version += 1;
                state.kept.version
            }
        };
        state.kept.marks.insert(key.to_string(), Mark { token, version });
        state.dirty = true;
        version
    }

    /// The chain of a project broke. `off` stops further tries until the cache is cleared.
    pub(crate) fn lose(&self, key: &str, org: &str, off: bool) {
        let mut state = self.state();
        let org = format!("{org}|");
        state.kept.marks.remove(key);
        state.kept.items.retain(|k, _| !k.starts_with(&org));
        if off {
            state.off.insert(key.to_string());
        }
        state.epoch += 1;
        state.dirty = true;
    }

    pub(crate) fn list(&self, key: &str, version: u64) -> Option<Vec<u64>> {
        let now = self.now();
        let state = self.state();
        state.kept.lists.get(key).filter(|l| l.version == version && now - l.at < LIST).map(|l| l.ids.clone())
    }

    pub(crate) fn keep_list(&self, key: String, version: u64, ids: &[u64]) {
        let at = self.now();
        let mut state = self.state();
        state.kept.lists.retain(|_, l| at - l.at < LIST);
        state.kept.lists.insert(key, Listed { ids: ids.to_vec(), version, at });
        state.dirty = true;
    }

    pub(crate) fn epoch(&self) -> u64 {
        self.state().epoch
    }

    pub(crate) fn items(&self, key: &str, ids: &[u64]) -> HashMap<u64, Value> {
        let now = self.now();
        let state = self.state();
        let Some(items) = state.kept.items.get(key) else { return HashMap::new() };
        let fresh = |id: &u64| items.get(id).filter(|i| now - i.at < ITEM).map(|i| (*id, i.value.clone()));
        ids.iter().filter_map(fresh).collect()
    }

    /// Keeps items that were read after `epoch`, unless something was forgotten in between.
    pub(crate) fn keep_items(&self, key: &str, epoch: u64, values: &[Value]) {
        let at = self.now();
        let mut state = self.state();
        if state.epoch != epoch {
            return;
        }
        let items = state.kept.items.entry(key.to_string()).or_default();
        items.retain(|_, i| at - i.at < ITEM);
        for value in values {
            if let Some(id) = value.get("id").and_then(Value::as_u64) {
                items.insert(id, Item { value: value.clone(), at });
            }
        }
        state.dirty = true;
    }

    /// Writes the watermarks and what they cover to the file, if there is one.
    pub(crate) fn save(&self) {
        let Some(file) = self.file.as_ref().filter(|_| self.sync) else { return };
        let mut state = self.state();
        if !std::mem::take(&mut state.dirty) {
            return;
        }
        let saved = serde_json::to_value(&state.kept).map_err(|e| e.to_string()).and_then(|v| crate::storage::store::write_whole(file, &v));
        state.dirty = saved.is_err();
    }
}

/// A transport that does not ask twice for what cannot have changed.
pub struct Cached<T> {
    inner: T,
    cache: Cache,
}

impl<T: Transport> Cached<T> {
    pub fn new(inner: T) -> Self {
        Self { inner, cache: Cache::new() }
    }

    /// Follows the reporting revisions of each project, and reads again only what changed.
    /// The watermarks and the items they cover are kept in `file`.
    pub fn syncing(mut self, file: Option<PathBuf>) -> Self {
        let kept = file.as_ref().and_then(|f| serde_json::from_slice::<Kept>(&std::fs::read(f).ok()?).ok());
        if let Some(kept) = kept {
            self.cache.state().kept = kept;
        }
        (self.cache.sync, self.cache.file) = (true, file);
        self
    }

    pub fn with_clock(mut self, clock: fn() -> i64) -> Self {
        self.cache.clock = clock;
        self
    }

    pub fn inner(&self) -> &T {
        &self.inner
    }
}

impl<T: Transport> Transport for Cached<T> {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        if request.is_foreign() {
            return self.inner.send(request);
        }
        if changes_data(request) {
            // Also after the reply: a read that ran at the same time may hold the old value.
            self.cache.written();
            let reply = self.inner.send(request);
            self.cache.written();
            return reply;
        }
        let auth = request.headers.iter().find(|h| h.0.eq_ignore_ascii_case("authorization")).map_or("", |h| h.1.as_str());
        // The same address asked as a file and as JSON has two answers.
        let accept = request.headers.iter().find(|h| h.0.eq_ignore_ascii_case("accept")).map_or("", |h| h.1.as_str());
        let asked = (self.cache.hasher.hash_one(auth), format!("{} {accept}", request.url));
        let lifetime = lifetime(&request.url).filter(|_| request.method == Method::Get);
        if lifetime.is_some()
            && let Some(reply) = self.cache.reply(&asked)
            && reply.body.len() as u64 <= request.max_bytes
        {
            return Ok(reply);
        }
        let reply = self.inner.send(request)?;
        if reply.status == 401 || reply.status == 203 || (300..400).contains(&reply.status) {
            self.cache.refused(asked);
        } else if let Some(lifetime) = lifetime
            && reply.status == 200
            && !reply.too_large
            && reply.retry_after.is_none()
            && !reply.content_type.starts_with("text/html")
            && !(lifetime == IDENTITY && anonymous(&reply.body))
        {
            self.cache.keep_reply(asked, lifetime, &reply);
        }
        Ok(reply)
    }

    fn pause(&self, duration: Duration) {
        self.inner.pause(duration);
    }

    fn memo(&self) -> Option<&Memo> {
        self.inner.memo()
    }

    fn cache(&self) -> Option<&Cache> {
        Some(&self.cache)
    }

    fn forget(&self) {
        self.cache.clear();
    }

    fn stale(&self) {
        self.cache.written();
    }
}

fn anonymous(body: &[u8]) -> bool {
    let text = String::from_utf8_lossy(body);
    text.contains("aaaaaaaa-aaaa") || text.contains("\"Anonymous\"")
}
