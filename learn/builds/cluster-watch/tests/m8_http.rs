//! Milestone 8: a scrape over HTTP/1.1. The given framing is tested on
//! bytes, and passes before you write anything; your `get` and `scrape`
//! on 127.0.0.1, with a small server in a thread. A machine where the
//! tests cannot listen on the loopback fails those tests, unless
//! `WATCH_ALLOW_NO_SOCKET=1` is set: then each skips, with a line on the
//! terminal that counts them.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use watch::cluster::ScrapeFailure;
use watch::http::{self, HttpError, Url, decode_chunked, parse_response, parse_url};

static SKIPPED: AtomicUsize = AtomicUsize::new(0);

/// A listener on the loopback, or `None` (with a line on the terminal)
/// when it cannot listen and `WATCH_ALLOW_NO_SOCKET=1` allows skipping.
fn listen() -> Option<TcpListener> {
    match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => Some(l),
        Err(e) if std::env::var("WATCH_ALLOW_NO_SOCKET").as_deref() == Ok("1") => {
            let n = SKIPPED.fetch_add(1, Ordering::SeqCst) + 1;
            // Straight to the terminal: the test harness hides what a
            // passing test prints.
            let _ = writeln!(
                std::io::stderr(),
                "m8: skipped socket test {n} of 4: cannot listen on 127.0.0.1 ({e})"
            );
            None
        }
        Err(e) => panic!(
            "cannot listen on 127.0.0.1 ({e}): these tests need the loopback; set WATCH_ALLOW_NO_SOCKET=1 to skip them"
        ),
    }
}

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

#[test]
fn a_length_is_digits_only_and_one_number() {
    let head = "HTTP/1.1 200 OK\r\nContent-Length: ";
    let r = |rest: &str| parse_response(format!("{head}{rest}").as_bytes());
    assert!(r("+5\r\n\r\nhello").is_err(), "no sign (1*DIGIT)");
    assert!(
        r("5\r\nContent-Length: 6\r\n\r\nhello!").is_err(),
        "two lengths that differ"
    );
    assert!(r("5, 6\r\n\r\nhello!").is_err(), "a list that differs");
    assert_eq!(
        r("5\r\nContent-Length: 5\r\n\r\nhello").unwrap().body,
        b"hello",
        "the same twice is one"
    );
    assert_eq!(r("5, 5\r\n\r\nhello").unwrap().body, b"hello");
}

#[test]
fn a_chunk_size_is_hex_digits_only() {
    assert!(
        matches!(decode_chunked(b"+5\r\nhello\r\n0\r\n\r\n"), Err(HttpError::Malformed(m)) if m != "incomplete")
    );
    assert!(
        matches!(decode_chunked(b"0x5\r\nhello\r\n0\r\n\r\n"), Err(HttpError::Malformed(m)) if m != "incomplete")
    );
    assert!(
        matches!(decode_chunked(b"ffffffffffffffffff\r\n"), Err(HttpError::Malformed(m)) if m != "incomplete")
    );
}

#[test]
fn a_coding_after_chunked_is_read_to_the_close() {
    // RFC 9112 6.3: Transfer-Encoding overrides Content-Length; a last
    // coding that is not chunked ends at the close.
    let r = parse_response(
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\nContent-Length: 2\r\n\r\nabcd",
    )
    .unwrap();
    assert_eq!(r.body, b"abcd");
    let r = parse_response(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\nContent-Length: 2\r\n\r\n3\r\nabc\r\n0\r\n\r\n").unwrap();
    assert_eq!(r.body, b"abc");
    assert!(
        parse_response(b"HTTP/1.0 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n").is_err(),
        "HTTP/1.0 cannot"
    );
}

#[test]
fn interim_responses_are_skipped() {
    let r = parse_response(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 103 Early Hints\r\nLink: </a>\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi").unwrap();
    assert_eq!((r.status, r.body.as_slice()), (200, b"hi".as_slice()));
    assert!(
        parse_response(b"HTTP/1.1 100 Continue\r\n\r\n").is_err(),
        "no final response yet"
    );
}

#[test]
fn a_folded_header_line_continues_the_field() {
    let r = parse_response(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain;\r\n  version=0.0.4\r\nContent-Length: 0\r\n\r\n").unwrap();
    assert_eq!(r.header("content-type"), Some("text/plain; version=0.0.4"));
    assert!(parse_response(b"HTTP/1.1 200 OK\r\n folded: first\r\n\r\n").is_err());
}

/// Serves `responses`, one per connection, on a loopback port; `None` if
/// the test cannot listen and may skip.
fn serve(responses: Vec<Vec<u8>>) -> Option<String> {
    let listener = listen()?;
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
        ok("text/html; charset=utf-8"),
        b"HTTP/1.1 204 No Content\r\nContent-Type: text/plain\r\n\r\n".to_vec(),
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
    assert!(
        matches!(http::scrape(&url, t), Err(ScrapeFailure::BadResponse(_))),
        "and HTML"
    );
    assert!(
        matches!(http::scrape(&url, t), Err(ScrapeFailure::BadResponse(m)) if m.contains("204")),
        "Prometheus wants 200, not any 2xx"
    );
}

#[test]
fn a_server_that_does_not_answer_times_out() {
    let Some(listener) = listen() else {
        return;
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
fn one_deadline_bounds_a_slow_answer() {
    // A server that sends a byte every 100 ms: each read is quick, but the
    // whole exchange is not. A timeout per read would wait for all of it.
    let Some(listener) = listen() else {
        return;
    };
    let url = format!("http://{}/metrics", listener.local_addr().unwrap());
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            read_request(&mut stream);
            let answer =
                b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 100\r\n\r\n";
            for byte in answer.iter().take(30) {
                if stream.write_all(&[*byte]).is_err() {
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
    });
    let start = Instant::now();
    assert_eq!(
        http::scrape(&url, Duration::from_millis(300)),
        Err(ScrapeFailure::Timeout)
    );
    let took = start.elapsed();
    assert!(
        took < Duration::from_millis(800),
        "one deadline for the whole exchange: {took:?}"
    );
}

#[test]
fn a_closed_port_is_a_connection_failure() {
    let Some(listener) = listen() else {
        return;
    };
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    // The listener is closed: nothing listens on the port now.
    let got = http::scrape(
        &format!("http://127.0.0.1:{port}/metrics"),
        Duration::from_secs(2),
    );
    assert!(matches!(got, Err(ScrapeFailure::Connection(_))), "{got:?}");
}
