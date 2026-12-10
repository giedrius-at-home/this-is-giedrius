//! Milestone 8: a scrape over HTTP/1.1. Parsing is tested on bytes; the
//! exchange on 127.0.0.1 with a small server in a thread (skipped, with a
//! line saying so, if the test cannot listen on the loopback).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use watch::cluster::ScrapeFailure;
use watch::http::{self, HttpError, Url, decode_chunked, parse_response, parse_url};

#[test]
fn urls() {
    assert_eq!(
        parse_url("http://127.0.0.1:9100/metrics"),
        Ok(Url {
            host: "127.0.0.1".into(),
            port: 9100,
            path: "/metrics".into()
        })
    );
    assert_eq!(
        parse_url("http://node01"),
        Ok(Url {
            host: "node01".into(),
            port: 80,
            path: "/".into()
        })
    );
    assert_eq!(parse_url("http://node01:9100").unwrap().path, "/");
    for bad in [
        "https://node01/metrics",
        "node01:9100/metrics",
        "http://:9100/",
        "http://node01:99999/",
        "http://node01:x/",
    ] {
        assert!(matches!(parse_url(bad), Err(HttpError::BadUrl(_))), "{bad}");
    }
    let r = http::request(&parse_url("http://127.0.0.1:9100/metrics").unwrap());
    assert!(r.starts_with("GET /metrics HTTP/1.1\r\n"), "{r}");
    assert!(r.contains("\r\nHost: 127.0.0.1:9100\r\n"));
    assert!(r.ends_with("\r\n\r\n"));
}

#[test]
fn a_response_with_a_length() {
    let r = parse_response(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/plain; version=0.0.4; charset=utf-8\r\ncontent-length: 4\r\n\r\nup 1 and more",
    )
    .unwrap();
    assert_eq!(r.status, 200);
    assert_eq!(
        r.header("CONTENT-TYPE"),
        Some("text/plain; version=0.0.4; charset=utf-8")
    );
    assert_eq!(r.body, b"up 1", "the body ends at Content-Length");
    assert!(matches!(
        parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort"),
        Err(HttpError::Malformed(_))
    ));
    assert!(matches!(
        parse_response(b"HTTP/1.1 200 OK\r\n"),
        Err(HttpError::Malformed(_))
    ));
    assert!(matches!(
        parse_response(b"SSH-2.0-OpenSSH\r\n\r\n"),
        Err(HttpError::Malformed(_))
    ));
    assert!(matches!(
        parse_response(b"HTTP/1.1 abc OK\r\n\r\n"),
        Err(HttpError::Malformed(_))
    ));
    // Without a length, the body is what came before the close.
    let r = parse_response(b"HTTP/1.0 200 OK\r\n\r\nx 1\n").unwrap();
    assert_eq!(r.body, b"x 1\n");
}

#[test]
fn chunked_bodies() {
    let body = b"4;ext=1\r\nup 1\r\nA\r\n\nx 2\ny 300\r\n0\r\nTrailer: yes\r\n\r\n";
    assert_eq!(decode_chunked(body).unwrap(), b"up 1\nx 2\ny 300");
    let mut whole = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
    whole.extend_from_slice(body);
    assert_eq!(parse_response(&whole).unwrap().body, b"up 1\nx 2\ny 300");
    // Cut anywhere, it is incomplete, not wrong.
    for cut in 0..body.len() {
        assert_eq!(
            decode_chunked(&body[..cut]),
            Err(HttpError::Malformed("incomplete".into())),
            "cut at {cut}"
        );
    }
    assert!(matches!(decode_chunked(b"zz\r\n"), Err(HttpError::Malformed(m)) if m != "incomplete"));
    assert!(
        matches!(decode_chunked(b"2\r\nabc\r\n0\r\n\r\n"), Err(HttpError::Malformed(m)) if m != "incomplete")
    );
}

/// Serves `responses`, one per connection, on a loopback port; `None` if
/// the test cannot listen.
fn serve(responses: Vec<Vec<u8>>) -> Option<String> {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            println!("skipped: cannot listen on 127.0.0.1 ({e})");
            return None;
        }
    };
    let addr = listener.local_addr().ok()?;
    thread::spawn(move || {
        for response in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            read_request(&mut stream);
            // Write in pieces, as a server may.
            for piece in response.chunks(7) {
                if stream.write_all(piece).is_err() {
                    break;
                }
            }
        }
    });
    Some(format!("http://{addr}/metrics"))
}

fn read_request(stream: &mut TcpStream) -> Vec<u8> {
    let mut got = Vec::new();
    let mut buf = [0u8; 512];
    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    }
    got
}

const PAGE: &str = "# TYPE up gauge\nlab_requests_total 73\n";

fn ok(content_type: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\r\n{PAGE}",
        PAGE.len()
    )
    .into_bytes()
}

#[test]
fn a_scrape_over_the_loopback() {
    let chunked = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{PAGE}\r\n0\r\n\r\n",
        PAGE.len()
    );
    let Some(url) = serve(vec![
        ok("text/plain; version=0.0.4; charset=utf-8"),
        chunked.into_bytes(),
        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(),
        ok("application/json"),
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{PAGE}",
            PAGE.len()
        )
        .into_bytes(),
    ]) else {
        return;
    };
    let t = Duration::from_secs(5);
    assert_eq!(http::scrape(&url, t).as_deref(), Ok(PAGE));
    assert_eq!(http::scrape(&url, t).as_deref(), Ok(PAGE), "chunked");
    assert!(
        matches!(http::scrape(&url, t), Err(ScrapeFailure::BadResponse(m)) if m.contains("404"))
    );
    assert!(
        matches!(http::scrape(&url, t), Err(ScrapeFailure::BadResponse(_))),
        "a content type that is not the text format fails the scrape"
    );
    assert!(
        matches!(http::scrape(&url, t), Err(ScrapeFailure::BadResponse(_))),
        "so does a missing one"
    );
}

#[test]
fn a_server_that_does_not_answer_times_out() {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            println!("skipped: cannot listen on 127.0.0.1 ({e})");
            return;
        }
    };
    let url = format!("http://{}/metrics", listener.local_addr().unwrap());
    let holder = thread::spawn(move || {
        // Accept, read the request, say nothing, then hang up.
        if let Ok((mut stream, _)) = listener.accept() {
            read_request(&mut stream);
            thread::sleep(Duration::from_millis(1_500));
        }
    });
    let start = Instant::now();
    assert_eq!(
        http::scrape(&url, Duration::from_millis(300)),
        Err(ScrapeFailure::Timeout)
    );
    let took = start.elapsed();
    assert!(
        took < Duration::from_millis(1_200),
        "the timeout bounds the scrape: {took:?}"
    );
    holder.join().unwrap();
}

#[test]
fn a_closed_port_is_a_connection_failure() {
    let port = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l.local_addr().unwrap().port(),
        Err(e) => {
            println!("skipped: cannot listen on 127.0.0.1 ({e})");
            return;
        }
    };
    // The listener is closed: nothing listens on the port now.
    let got = http::scrape(
        &format!("http://127.0.0.1:{port}/metrics"),
        Duration::from_secs(2),
    );
    assert!(matches!(got, Err(ScrapeFailure::Connection(_))), "{got:?}");
}
