//! What this process already read from Azure DevOps and may use again for a short time.
//! It lives with the transport, so a test transport without one behaves as before. Nothing is written to disk.

use std::any::Any;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::accounts::credentials::Secret;

#[derive(Default)]
pub struct Memo(Mutex<Vec<Entry>>);

struct Entry {
    topic: &'static str,
    about: String,
    token: Secret,
    until: Instant,
    value: Arc<dyn Any + Send + Sync>,
}

impl Memo {
    fn entries(&self) -> MutexGuard<'_, Vec<Entry>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// An answer is only given back to the same PAT that read it.
    pub(crate) fn get<T: Any + Send + Sync>(&self, topic: &str, about: &str, token: &Secret) -> Option<Arc<T>> {
        let now = Instant::now();
        let entries = self.entries();
        let entry = entries.iter().find(|e| e.topic == topic && e.about == about && e.token == *token && e.until > now)?;
        entry.value.clone().downcast().ok()
    }

    pub(crate) fn put<T: Any + Send + Sync>(&self, topic: &'static str, about: &str, token: &Secret, keep: Duration, value: Arc<T>) {
        let now = Instant::now();
        let mut entries = self.entries();
        entries.retain(|e| e.until > now && !(e.topic == topic && e.about == about && e.token == *token));
        entries.push(Entry { topic, about: about.to_string(), token: token.clone(), until: now + keep, value });
    }

    pub(crate) fn forget(&self, token: &Secret) {
        self.entries().retain(|e| e.token != *token);
    }
}
