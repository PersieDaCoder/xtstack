mod support;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use xtstack_core::client::{Client, ErrorKind, HttpRequest, HttpResponse, Method, Transport, UreqTransport};
use xtstack_core::credentials::Secret;
use support::{Fake, basic, json, status};

const URL: &str = "https://dev.azure.com/contoso/_apis/connectionData";

fn call(fake: &Fake, url: &str) -> Result<serde_json::Value, xtstack_core::client::AdoError> {
    let token = Secret::new("sekret".into());
    Client::new(fake, &token, "contoso", "dev@example.com").get_json(url, "read identity", "Identity (read)")
}

#[test]
fn sends_basic_auth_and_suppresses_sign_in_redirect() {
    let fake = Fake::default().on(Method::Get, "connectionData", json(serde_json::json!({"ok": 1})));
    assert_eq!(call(&fake, URL).unwrap()["ok"], 1);
    let seen = fake.seen.lock().unwrap();
    let header = |name: &str| seen[0].headers.iter().find(|h| h.0 == name).map(|h| h.1.clone());
    assert_eq!(header("Authorization"), Some(basic("sekret")));
    assert_eq!(header("X-TFS-FedAuthRedirect"), Some("Suppress".into()));
}

#[test]
fn a_printed_request_never_shows_the_credential() {
    let fake = Fake::default().on(Method::Get, "connectionData", json(serde_json::json!({})));
    call(&fake, URL).unwrap();
    let printed = format!("{:?}", fake.seen.lock().unwrap());
    let encoded = basic("sekret").replace("Basic ", "");
    assert!(printed.contains("Authorization"));
    assert!(!printed.contains(&encoded) && !printed.contains("sekret"), "{printed}");
}

#[test]
fn never_sends_credentials_outside_azure_devops() {
    for url in [
        "https://example.com/contoso/_apis/x",
        "http://dev.azure.com/contoso/_apis/x",
        "https://dev.azure.com.example.com/contoso/_apis/x",
        "https://user@dev.azure.com/contoso/_apis/x",
        "https://dev.azure.com:8443/contoso/_apis/x",
        "https://dev.azure.com/otherorg/_apis/x",
        "https://dev.azure.com/contoso/../otherorg/_apis/x",
    ] {
        let fake = Fake::default();
        assert_eq!(call(&fake, url).unwrap_err().kind, ErrorKind::Blocked, "{url}");
        assert!(fake.urls().is_empty(), "{url}");
    }
}

#[test]
fn post_is_limited_to_the_two_read_only_endpoints() {
    let fake = Fake::default().on(Method::Post, "wiql", json(serde_json::json!({})));
    let token = Secret::new("sekret".into());
    let client = Client::new(&fake, &token, "contoso", "dev@example.com");
    let body = serde_json::json!({});
    assert!(client.post_read("https://dev.azure.com/contoso/p/_apis/wit/wiql?api-version=7.1", &body, "q", "s").is_ok());
    for url in [
        "https://dev.azure.com/contoso/p/_apis/wit/workitems/$Task?api-version=7.1",
        "https://dev.azure.com/contoso/p/_apis/git/repositories/r/pullRequests/1/threads?x=/_apis/wit/wiql",
    ] {
        assert_eq!(client.post_read(url, &body, "q", "s").unwrap_err().kind, ErrorKind::Blocked);
    }
    assert_eq!(fake.urls().len(), 1);
}

#[test]
fn redirect_203_and_html_mean_not_signed_in() {
    let html = HttpResponse { content_type: "text/html; charset=utf-8".into(), body: b"<html>".to_vec(), ..status(200) };
    let disguised = HttpResponse { body: b"  <!DOCTYPE html>".to_vec(), ..status(200) };
    for response in [status(302), status(203), html, disguised] {
        let fake = Fake::default().on(Method::Get, "connectionData", response);
        assert_eq!(call(&fake, URL).unwrap_err().kind, ErrorKind::NotSignedIn);
    }
}

#[test]
fn errors_name_account_and_org_and_list_causes() {
    for (code, kind, word) in [
        (401, ErrorKind::Unauthorized, "scope"),
        (403, ErrorKind::Forbidden, "permission"),
        (404, ErrorKind::NotFound, "hidden"),
    ] {
        let fake = Fake::default().on(Method::Get, "connectionData", status(code));
        let error = call(&fake, URL).unwrap_err();
        assert_eq!((error.kind, error.status), (kind, Some(code)));
        let text = error.to_string();
        for part in ["dev@example.com", "contoso", "read identity", word] {
            assert!(text.contains(part), "{text}");
        }
        assert!(!text.contains("sekret"));
    }
}

#[test]
fn honours_retry_after_then_succeeds() {
    let throttled = HttpResponse { retry_after: Some(7), ..status(429) };
    let fake = Fake::default()
        .on(Method::Get, "connectionData", throttled)
        .on(Method::Get, "connectionData", json(serde_json::json!({})));
    assert!(call(&fake, URL).is_ok());
    assert_eq!(*fake.pauses.lock().unwrap(), [Duration::from_secs(7)]);
}

#[test]
fn gives_up_on_429_and_does_not_sleep_for_very_long() {
    let fake = Fake::default().on(Method::Get, "connectionData", HttpResponse { retry_after: Some(900), ..status(429) });
    let error = call(&fake, URL).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Throttled);
    assert!(error.to_string().contains("900"));
    assert!(fake.pauses.lock().unwrap().is_empty());
    let fake = Fake::default().on(Method::Get, "connectionData", status(429));
    assert_eq!(call(&fake, URL).unwrap_err().kind, ErrorKind::Throttled);
    assert_eq!(fake.urls().len(), 3);
}

#[test]
fn pauses_when_a_successful_reply_asks_for_it() {
    let fake = Fake::default().on(Method::Get, "connectionData", HttpResponse { retry_after: Some(2), ..status(200) });
    assert!(call(&fake, URL).is_ok());
    assert_eq!(*fake.pauses.lock().unwrap(), [Duration::from_secs(2)]);
}

fn serve_once(reply: &'static str) -> (String, std::thread::JoinHandle<usize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buffer = [0u8; 4096];
        let _ = stream.read(&mut buffer).unwrap();
        stream.write_all(reply.as_bytes()).unwrap();
        drop(stream);
        listener.set_nonblocking(true).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        1 + usize::from(listener.accept().is_ok())
    });
    (address, handle)
}

fn request(url: String, max_bytes: u64) -> HttpRequest {
    HttpRequest { method: Method::Get, url, headers: Vec::new(), body: None, max_bytes }
}

#[test]
fn real_transport_does_not_follow_redirects() {
    let (address, server) =
        serve_once("HTTP/1.1 302 Found\r\nLocation: /again\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let response = UreqTransport::new(false).send(&request(format!("{address}/start"), 100)).unwrap();
    assert_eq!(response.status, 302);
    assert_eq!(server.join().unwrap(), 1);
}

#[test]
fn real_transport_reads_retry_after_and_caps_the_body() {
    let (address, server) = serve_once(
        "HTTP/1.1 429 Too Many\r\nRetry-After: 12\r\nContent-Length: 8\r\nConnection: close\r\n\r\nabcdefgh",
    );
    let response = UreqTransport::new(false).send(&request(address, 4)).unwrap();
    assert_eq!((response.status, response.retry_after, response.too_large), (429, Some(12), true));
    server.join().unwrap();
}

#[test]
fn production_transport_refuses_plain_http() {
    assert!(UreqTransport::new(true).send(&request("http://127.0.0.1:1/".into(), 1)).is_err());
}
