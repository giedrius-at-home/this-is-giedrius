//! Milestone 8: the client over a real socket.
//!
//! Run: `cargo test --test m8_http`
//!
//! The tests that need a socket start the given service on 127.0.0.1 on
//! a port the system picks. Where that cannot be bound they fail, unless
//! `HWDOC_ALLOW_NO_SOCKET=1` is set: then each says on one line that it
//! skipped, with how many have skipped so far, and passes.

use std::io::{BufReader, Cursor};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use hwdoc::fleet::Fleet;
use hwdoc::http::{self, Auth, HttpClient};
use hwdoc::redfish;
use hwdoc::server::{self, Options, Service};
use hwdoc::transport::{Transport, TransportError};

#[test]
fn base64_matches_rfc_4648() {
    let vectors = [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ];
    for (plain, encoded) in vectors {
        assert_eq!(http::base64(plain.as_bytes()), encoded, "{plain:?}");
    }
    // RFC 7617's example credentials.
    assert_eq!(
        http::base64(b"Aladdin:open sesame"),
        "QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
    );
    assert_eq!(http::base64(&[0xFB, 0xFF]), "+/8=");
}

fn read(bytes: &[u8]) -> Result<http::HttpResponse, TransportError> {
    http::read_response(&mut BufReader::new(Cursor::new(bytes.to_vec())))
}

#[test]
fn a_body_ends_where_its_length_says() {
    let mut r = BufReader::new(Cursor::new(
        b"HTTP/1.1 200 OK\r\ncontent-LENGTH: 5\r\nX-A: b\r\n\r\nhelloHTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n\r\n{}"
            .to_vec(),
    ));
    let first = http::read_response(&mut r).unwrap();
    assert_eq!(first.status, 200);
    assert_eq!(first.body, b"hello");
    assert_eq!(first.header("x-a"), Some("b"));
    assert_eq!(first.header("Content-Length"), Some("5"));
    let second = http::read_response(&mut r).unwrap();
    assert_eq!(second.status, 404);
    assert_eq!(second.body, b"{}");
}

#[test]
fn a_chunked_body_with_extensions_and_trailers() {
    let r = read(
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4;note=\"x\"\r\nWiki\r\nA\r\npedia in\r\n\r\n0e\r\nchunks. abcdef\r\n000\r\nX-Trailer: 1\r\n\r\n",
    )
    .unwrap();
    assert_eq!(r.body, b"Wikipedia in\r\nchunks. abcdef");
}

#[test]
fn transfer_encoding_overrides_content_length() {
    let mut cursor = BufReader::new(Cursor::new(
        b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nTransfer-Encoding: chunked\r\n\r\n6\r\nabcdef\r\n0\r\n\r\nHTTP/1.1 204 No Content\r\n\r\n"
            .to_vec(),
    ));
    let r = http::read_response(&mut cursor).unwrap();
    assert_eq!(r.body, b"abcdef");
    let next = http::read_response(&mut cursor).unwrap();
    assert_eq!(next.status, 204);
    assert!(next.body.is_empty());
}

#[test]
fn a_list_of_one_length_is_that_length() {
    let r = read(b"HTTP/1.1 200 OK\r\nContent-Length: 5, 5\r\n\r\nhello").unwrap();
    assert_eq!(r.body, b"hello");
}

#[test]
fn a_coding_other_than_chunked_last_runs_to_the_close() {
    // RFC 9112 6.3, item 4: chunked is not last, so the body ends at the
    // close, whatever Content-Length says.
    let r = read(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\nContent-Length: 2\r\n\r\nabcdef")
        .unwrap();
    assert_eq!(r.body, b"abcdef");
    assert!(r.close);
}

#[test]
fn a_folded_header_is_joined_with_a_space() {
    // RFC 9112 5.2: each obs-fold is replaced with SP.
    let r = read(b"HTTP/1.1 200 OK\r\nX-A: one\r\n two\r\nContent-Length: 0\r\n\r\n").unwrap();
    assert_eq!(r.header("x-a"), Some("one two"));
}

#[test]
fn an_interim_response_is_skipped() {
    // RFC 9110 15.2: a 1xx comes before the final response.
    let r = read(
        b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 103 Early Hints\r\nLink: </x>\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}",
    )
    .unwrap();
    assert_eq!(r.status, 200);
    assert_eq!(r.body, b"{}");
}

#[test]
fn without_a_length_the_body_runs_to_the_close() {
    let r = read(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nall of it").unwrap();
    assert_eq!(r.body, b"all of it");
}

#[test]
fn a_broken_response_is_an_error() {
    for bad in [
        &b""[..],
        b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort",
        b"HTTP/1.1 200 OK\r\nContent-Length: ten\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabcdef\r\n0\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n",
        b"SSH-2.0-OpenSSH\r\n\r\n",
        b"HTTP/1.1 2000 OK\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nNo colon here\r\n\r\n",
        // 1*DIGIT and 1*HEXDIG: no sign.
        b"HTTP/1.1 200 OK\r\nContent-Length: +5\r\n\r\nhello",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n+5\r\nhello\r\n0\r\n\r\n",
        // Two lengths that differ (RFC 9112 6.3, item 5).
        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nContent-Length: 6\r\n\r\nhello!",
        b"HTTP/1.1 200 OK\r\nContent-Length: 5, 6\r\n\r\nhello!",
        // Transfer-Encoding in an HTTP/1.0 message (RFC 9112 6.1).
        b"HTTP/1.0 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n",
    ] {
        assert!(
            matches!(read(bad), Err(TransportError::Protocol(_))),
            "{:?}",
            String::from_utf8_lossy(bad)
        );
    }
}

static SKIPPED: AtomicU32 = AtomicU32::new(0);

/// The model's first server behind the given service. When 127.0.0.1
/// cannot be bound: a failure, or with `HWDOC_ALLOW_NO_SOCKET=1`, `None`
/// and a line saying so.
fn start(options: Options) -> Option<Service> {
    let tree = Fleet::generate(1).servers[0].redfish.clone();
    match server::serve(tree, "admin", "model-password", options) {
        Ok(s) => Some(s),
        Err(e) => {
            let allowed = std::env::var("HWDOC_ALLOW_NO_SOCKET").is_ok_and(|v| v == "1");
            assert!(
                allowed,
                "cannot bind 127.0.0.1 ({e}); set HWDOC_ALLOW_NO_SOCKET=1 to skip"
            );
            let n = SKIPPED.fetch_add(1, Ordering::Relaxed) + 1;
            println!("skipped: cannot bind 127.0.0.1 ({e}); {n} skipped so far");
            None
        }
    }
}

fn basic() -> Auth {
    Auth::Basic {
        user: "admin".to_owned(),
        password: "model-password".to_owned(),
    }
}

const TIMEOUT: Duration = Duration::from_secs(5);

#[test]
fn a_crawl_over_one_kept_alive_connection() {
    let Some(service) = start(Options::default()) else {
        return;
    };
    let mut client = HttpClient::new(service.addr(), basic(), TIMEOUT);
    let crawl = redfish::crawl(&mut client).unwrap();
    let paths = service.tree().paths();
    assert_eq!(crawl.resources.len(), paths.len());
    assert!(crawl.failed.is_empty());
    assert!(service.tree().served_twice().is_empty());
    assert_eq!(service.connections(), 1, "one connection, kept alive");
    assert_eq!(client.connections(), 1);
    assert_eq!(service.requests() as usize, paths.len());
}

#[test]
fn a_session_logs_in_once() {
    let Some(service) = start(Options::default()) else {
        return;
    };
    let auth = Auth::Session {
        user: "admin".to_owned(),
        password: "model-password".to_owned(),
    };
    let mut client = HttpClient::new(service.addr(), auth, TIMEOUT);
    let crawl = redfish::crawl(&mut client).unwrap();
    assert_eq!(crawl.resources.len(), service.tree().paths().len());
    assert_eq!(
        service.requests() as usize,
        service.tree().paths().len() + 1,
        "one POST, then every GET with the token"
    );
}

#[test]
fn wrong_credentials_are_refused() {
    let Some(service) = start(Options::default()) else {
        return;
    };
    for auth in [
        Auth::Basic {
            user: "admin".to_owned(),
            password: "wrong".to_owned(),
        },
        Auth::Session {
            user: "admin".to_owned(),
            password: "wrong".to_owned(),
        },
    ] {
        let mut client = HttpClient::new(service.addr(), auth, TIMEOUT);
        assert!(matches!(
            client.get("/redfish/v1/"),
            Err(TransportError::Unauthorized)
        ));
    }
}

#[test]
fn a_chunked_service_with_a_wrong_length_reads_whole() {
    let Some(service) = start(Options {
        chunked: Some(700),
        conflicting_length: true,
        ..Options::default()
    }) else {
        return;
    };
    let mut client = HttpClient::new(service.addr(), basic(), TIMEOUT);
    let crawl = redfish::crawl(&mut client).unwrap();
    assert_eq!(crawl.resources.len(), service.tree().paths().len());
    assert!(crawl.failed.is_empty());
    // A client may close after each such response (the safer choice) or
    // keep the connection; either way it opened at least one.
    assert!(service.connections() >= 1);
    let missing = client.get("/redfish/v1/Nothing").unwrap();
    assert_eq!(missing.status, 404);
}

#[test]
fn a_silent_service_times_out() {
    let Some(service) = start(Options {
        silent: true,
        ..Options::default()
    }) else {
        return;
    };
    let mut client = HttpClient::new(service.addr(), basic(), Duration::from_millis(300));
    let started = Instant::now();
    assert!(matches!(
        client.get("/redfish/v1/"),
        Err(TransportError::Timeout)
    ));
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn a_service_that_says_close_gets_a_connection_a_request() {
    let Some(service) = start(Options {
        announce_close: true,
        ..Options::default()
    }) else {
        return;
    };
    // The service answers nothing more on a connection it said `close`
    // on: a client that sends a second request there times out.
    let mut client = HttpClient::new(service.addr(), basic(), Duration::from_millis(300));
    for _ in 0..3 {
        assert_eq!(client.get("/redfish/v1/").unwrap().status, 200);
    }
    assert_eq!(service.connections(), 3, "Connection: close is obeyed");
    assert_eq!(service.requests(), 3);
}

#[test]
fn a_connection_closed_without_a_word_is_opened_again() {
    let Some(service) = start(Options {
        drop_after: true,
        ..Options::default()
    }) else {
        return;
    };
    let mut client = HttpClient::new(service.addr(), basic(), TIMEOUT);
    assert_eq!(client.get("/redfish/v1/").unwrap().status, 200);
    // The kept connection was closed at the far end: the second GET finds
    // that out and succeeds on a new one.
    assert_eq!(client.get("/redfish/v1/Systems").unwrap().status, 200);
    assert_eq!(service.requests(), 2);
    assert_eq!(service.connections(), 2);
}
