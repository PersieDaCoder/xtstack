#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use xtstack_core::accounts::Vault;
use xtstack_core::client::{HttpRequest, HttpResponse, Method, Transport};
use xtstack_core::credentials::Secret;

type Route = (Method, String, Vec<HttpResponse>);

#[derive(Default)]
pub struct Fake {
    routes: Mutex<Vec<Route>>,
    pub seen: Mutex<Vec<HttpRequest>>,
    pub pauses: Mutex<Vec<Duration>>,
}

impl Fake {
    pub fn on(self, method: Method, needle: &str, response: HttpResponse) -> Self {
        {
            let mut routes = self.routes.lock().unwrap();
            match routes.iter_mut().find(|r| r.0 == method && r.1 == needle) {
                Some(route) => route.2.push(response),
                None => routes.push((method, needle.to_string(), vec![response])),
            }
        }
        self
    }

    pub fn urls(&self) -> Vec<String> {
        self.seen.lock().unwrap().iter().map(|r| r.url.clone()).collect()
    }
}

impl Transport for Fake {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.seen.lock().unwrap().push(request.clone());
        let auth = request.headers.iter().find(|h| h.0 == "Authorization").map(|h| h.1.clone());
        let mut routes = self.routes.lock().unwrap();
        let found = routes.iter_mut().find(|route| {
            let (needle, token) = match route.1.split_once(" as ") {
                Some((needle, token)) => (needle, Some(token)),
                None => (route.1.as_str(), None),
            };
            route.0 == request.method
                && request.url.contains(needle)
                && token.is_none_or(|token| auth.as_deref() == Some(basic(token).as_str()))
        });
        match found {
            Some(route) if route.2.len() > 1 => Ok(route.2.remove(0)),
            Some(route) => Ok(route.2[0].clone()),
            None => Ok(status(404)),
        }
    }

    fn pause(&self, duration: Duration) {
        self.pauses.lock().unwrap().push(duration);
    }
}

#[derive(Default)]
pub struct FakeVault {
    pub kept: Mutex<BTreeMap<String, Secret>>,
    pub locked: Mutex<bool>,
}

impl FakeVault {
    pub fn names(&self) -> Vec<String> {
        self.kept.lock().unwrap().keys().cloned().collect()
    }

    pub fn holds(&self, name: &str, token: &str) -> bool {
        self.kept.lock().unwrap().get(name) == Some(&Secret::new(token.into()))
    }

    fn open(&self) -> Result<(), String> {
        if *self.locked.lock().unwrap() { Err("access denied".into()) } else { Ok(()) }
    }
}

impl Vault for FakeVault {
    fn read(&self, name: &str) -> Result<Option<Secret>, String> {
        self.open()?;
        Ok(self.kept.lock().unwrap().get(name).cloned())
    }

    fn write(&self, name: &str, secret: &Secret) -> Result<(), String> {
        self.open()?;
        self.kept.lock().unwrap().insert(name.into(), secret.clone());
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        self.open()?;
        self.kept.lock().unwrap().remove(name);
        Ok(())
    }
}

pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Folder {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("xtstack-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    pub fn text(&self) -> String {
        let files = std::fs::read_dir(&self.0).unwrap();
        files.map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap_or_default()).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn basic(token: &str) -> String {
    use base64::Engine;
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!(":{token}")))
}

pub fn status(code: u16) -> HttpResponse {
    HttpResponse {
        status: code,
        content_type: "application/json".into(),
        retry_after: None,
        body: b"{}".to_vec(),
        too_large: false,
    }
}

pub fn json(body: serde_json::Value) -> HttpResponse {
    HttpResponse { body: body.to_string().into_bytes(), ..status(200) }
}

pub fn bytes(body: &[u8]) -> HttpResponse {
    HttpResponse { content_type: "application/octet-stream".into(), body: body.to_vec(), ..status(200) }
}

pub fn identity(id: &str, email: &str, name: &str) -> HttpResponse {
    json(serde_json::json!({
        "authenticatedUser": {
            "id": id,
            "providerDisplayName": name,
            "properties": { "Account": { "$value": email } }
        }
    }))
}
