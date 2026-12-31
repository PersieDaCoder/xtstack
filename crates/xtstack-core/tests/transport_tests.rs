use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use xtstack_core::ado_http::client::{HttpRequest, Method, Transport, UreqTransport};

fn read_request(stream: &mut std::net::TcpStream) -> Option<String> {
    let mut got = Vec::new();
    let mut part = [0u8; 4096];
    loop {
        let text = String::from_utf8_lossy(&got).into_owned();
        if let Some(end) = text.find("\r\n\r\n") {
            let length =
                text.to_lowercase().split("content-length: ").nth(1).and_then(|r| r.split("\r\n").next()?.parse().ok()).unwrap_or(0);
            if got.len() >= end + 4 + length {
                return Some(text);
            }
        }
        match stream.read(&mut part) {
            Ok(0) | Err(_) => return None,
            Ok(count) => got.extend_from_slice(&part[..count]),
        }
    }
}

fn serve(answers: usize) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/x", listener.local_addr().unwrap());
    let (send, seen) = channel();
    std::thread::spawn(move || {
        let mut left = answers;
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            while let Some(request) = read_request(&mut stream) {
                if send.send(request).is_err() || left == 0 {
                    break;
                }
                left -= 1;
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}").unwrap();
            }
        }
    });
    (url, seen)
}

fn request(method: Method, url: &str, body: Option<&[u8]>) -> HttpRequest {
    let headers = vec![("Content-Type".to_string(), "application/json-patch+json".to_string())];
    HttpRequest { method, url: url.into(), headers, body: body.map(<[u8]>::to_vec), max_bytes: 1000 }
}

#[test]
fn every_method_reaches_the_server_with_its_body() {
    let (url, seen) = serve(9);
    let transport = UreqTransport::new(false);
    for (method, name, body) in [
        (Method::Patch, "PATCH", Some(&b"[1]"[..])),
        (Method::Put, "PUT", Some(b"{}")),
        (Method::Post, "POST", Some(b"abc")),
        (Method::Delete, "DELETE", None),
        (Method::Delete, "DELETE", Some(b"{\"id\":1}")),
    ] {
        assert_eq!(transport.send(&request(method, &url, body)).unwrap().status, 200);
        let got = seen.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(got.starts_with(&format!("{name} /x ")) && got.ends_with(std::str::from_utf8(body.unwrap_or_default()).unwrap()), "{got}");
        assert!(got.to_lowercase().contains("content-type: application/json-patch+json"));
    }
}

#[test]
fn a_write_without_an_answer_is_not_sent_again_by_the_transport() {
    for (answers, method) in [(0, Method::Post), (1, Method::Post), (1, Method::Patch), (1, Method::Delete), (1, Method::Put)] {
        let (url, seen) = serve(answers);
        let transport = UreqTransport::new(false);
        for _ in 0..answers {
            transport.send(&request(Method::Get, &url, None)).unwrap();
            seen.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        assert!(transport.send(&request(method, &url, Some(b"{}"))).is_err());
        assert!(seen.recv_timeout(Duration::from_secs(5)).is_ok());
        assert!(seen.recv_timeout(Duration::from_millis(300)).is_err(), "{method:?} was sent twice");
    }
}

#[test]
fn a_second_wave_of_parallel_reads_opens_no_new_connections() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/x", listener.local_addr().unwrap());
    let opened = Arc::new(AtomicUsize::new(0));
    let count = opened.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            count.fetch_add(1, Ordering::SeqCst);
            let mut stream = stream.unwrap();
            std::thread::spawn(move || {
                while read_request(&mut stream).is_some() {
                    std::thread::sleep(Duration::from_millis(100));
                    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}").unwrap();
                }
            });
        }
    });
    let transport = UreqTransport::new(false);
    for _ in 0..2 {
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| transport.send(&request(Method::Get, &url, None)).unwrap());
            }
        });
    }
    assert_eq!(opened.load(Ordering::SeqCst), 8);
}
