//! Milestone 8: the client over a real socket.
//!
//! Run: `cargo test --test m8_http`
//!
//! The tests that need a socket start the given service on 127.0.0.1 on
//! a port the system picks; where that cannot be bound, they say so on
//! one line and pass.

use std::io::{BufReader, Cursor};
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
    ] {
        assert!(
            matches!(read(bad), Err(TransportError::Protocol(_))),
            "{:?}",
            String::from_utf8_lossy(bad)
        );
    }
}

/// The model's first server behind the given service, or `None` (with a
/// line saying so) when 127.0.0.1 cannot be bound.
fn start(options: Options) -> Option<Service> {
    let tree = Fleet::generate(1).servers[0].redfish.clone();
    match server::serve(tree, "admin", "model-password", options) {
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("skipped: cannot bind 127.0.0.1 ({e})");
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
        silent: false,
    }) else {
        return;
    };
    let mut client = HttpClient::new(service.addr(), basic(), TIMEOUT);
    let crawl = redfish::crawl(&mut client).unwrap();
    assert_eq!(crawl.resources.len(), service.tree().paths().len());
    assert!(crawl.failed.is_empty());
    assert_eq!(service.connections(), 1);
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
