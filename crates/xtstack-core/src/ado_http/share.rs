//! One reply for a read that two loads ask for at the same time. The Home deep read and the list refresh
//! start together and both ask for identity, projects, pull request lists and threads.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::ado_http::cache::Cache;
use crate::ado_http::client::{HttpRequest, HttpResponse, Method, READ_ONLY_POSTS, Transport};
use crate::ado_http::memo::Memo;

/// URL, body, and a hash of the headers, so a reply is never given to another PAT.
type Key = (String, Option<Vec<u8>>, u64);

type Slot = Arc<Mutex<Option<(Instant, HttpResponse)>>>;

pub struct Shared {
    age: Duration,
    slots: Mutex<HashMap<Key, Slot>>,
    hashes: RandomState,
}

impl Shared {
    /// A reply is given again for `age`. Keep it short: a change made elsewhere is not seen for that long.
    pub fn new(age: Duration) -> Self {
        Self { age, slots: Mutex::default(), hashes: RandomState::new() }
    }

    /// Call after a write, so the next read sees it.
    pub fn forget(&self) {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }

    pub fn over<'a>(&'a self, through: &'a dyn Transport) -> Reads<'a> {
        Reads { shared: self, through }
    }

    fn slot(&self, request: &HttpRequest) -> Slot {
        let key = (request.url.clone(), request.body.clone(), self.hashes.hash_one((&request.headers, request.max_bytes)));
        let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        // A slot that someone else holds is in flight. A free one stays while its reply is young.
        slots.retain(|_, slot| {
            Arc::strong_count(slot) > 1
                || slot.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|(at, _)| at.elapsed() < self.age)
        });
        slots.entry(key).or_default().clone()
    }
}

pub struct Reads<'a> {
    shared: &'a Shared,
    through: &'a dyn Transport,
}

impl Transport for Reads<'_> {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        if request.is_foreign() {
            return self.through.send(request);
        }
        let path = request.url.split('?').next().unwrap_or_default();
        let read =
            request.method == Method::Get || (request.method == Method::Post && READ_ONLY_POSTS.iter().any(|end| path.ends_with(end)));
        if !read {
            let reply = self.through.send(request);
            self.shared.forget();
            return reply;
        }
        let slot = self.shared.slot(request);
        // Held while the request runs, so a second caller waits for this reply and sends nothing.
        let mut held = slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, reply)) = held.as_ref()
            && at.elapsed() < self.shared.age
        {
            return Ok(reply.clone());
        }
        let reply = self.through.send(request);
        // Only a clean success is kept. After an error or a throttle each caller asks for itself.
        if let Ok(got) = &reply
            && got.status == 200
            && !got.too_large
            && got.retry_after.is_none()
        {
            *held = Some((Instant::now(), got.clone()));
        }
        reply
    }

    fn pause(&self, duration: Duration) {
        self.through.pause(duration);
    }

    fn memo(&self) -> Option<&Memo> {
        self.through.memo()
    }

    fn cache(&self) -> Option<&Cache> {
        self.through.cache()
    }

    fn forget(&self) {
        self.shared.forget();
        self.through.forget();
    }

    fn stale(&self) {
        self.shared.forget();
        self.through.stale();
    }
}
