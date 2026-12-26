use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use xtstack_core::client::{Client, ErrorKind, HttpRequest, HttpResponse, Transport};
use xtstack_core::credentials::Secret;

struct Flaky {
    failures: usize,
    calls: AtomicUsize,
}

impl Transport for Flaky {
    fn send(&self, _: &HttpRequest) -> Result<HttpResponse, String> {
        if self.calls.fetch_add(1, Ordering::Relaxed) < self.failures {
            return Err("connection reset".into());
        }
        Ok(HttpResponse {
            status: 200,
            content_type: "application/json".into(),
            retry_after: None,
            body: b"{}".to_vec(),
            too_large: false,
        })
    }

    fn pause(&self, _: Duration) {}
}

fn call(transport: &Flaky) -> Result<serde_json::Value, xtstack_core::client::AdoError> {
    let token = Secret::new("sekret".into());
    Client::new(transport, &token, "contoso", "dev@example.com").get_json(
        "https://dev.azure.com/contoso/_apis/connectionData",
        "read identity",
        "Identity (read)",
    )
}

#[test]
fn retries_a_dropped_read_and_then_gives_up() {
    let once = Flaky { failures: 1, calls: AtomicUsize::new(0) };
    assert!(call(&once).is_ok());
    let always = Flaky { failures: 99, calls: AtomicUsize::new(0) };
    assert_eq!(call(&always).unwrap_err().kind, ErrorKind::Network);
    assert_eq!(always.calls.load(Ordering::Relaxed), 3);
}
