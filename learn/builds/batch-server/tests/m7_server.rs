//! Milestone 7: the server and the load test.
//!
//! Run with `cargo test --test m7_server`.
//!
//! The protocol byte for byte, the routes and their statuses, answers
//! equal to solo runs while requests are batched together, the metrics,
//! and the load generator's arithmetic. No test asks how fast anything
//! is. Every test that talks to a server runs on a thread of its own and
//! fails after 30 seconds rather than hang; servers listen on 127.0.0.1
//! on a port the system chooses.

mod common;

use std::io::{BufReader, Cursor};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use batch_server::model::{Model, text_of, tokens_of};
use batch_server::{
    Clock, Cost, HttpError, MS, Outcome, RealClock, Response, SECOND, Server, ServerConfig, Target,
    VirtualClock, constant_schedule, format_report, poisson_schedule, read_request, read_response,
    reason, report, request, run_closed, run_open, send_one,
};
use common::{solo, within};

const WAIT: Duration = Duration::from_secs(10);

fn parse(raw: &[u8]) -> Result<batch_server::HttpRequest, HttpError> {
    read_request(&mut BufReader::new(raw))
}

/// Held for reading while a test takes a port and for writing by the one
/// test that asks whether a port is free again: the tests of this file run
/// at the same time, and the system may give a port just freed to the next
/// server that asks.
static PORTS: RwLock<()> = RwLock::new(());

fn start(config: ServerConfig) -> Server {
    let _taking = PORTS.read().unwrap_or_else(|e| e.into_inner());
    Server::start(config, Model::new(), Arc::new(RealClock::new()), 0).expect("a server")
}

fn post(addr: SocketAddr, target: &str, body: &str) -> Response {
    request(addr, "POST", target, body.as_bytes(), WAIT).expect("an answer")
}

fn get(addr: SocketAddr, target: &str) -> Response {
    request(addr, "GET", target, b"", WAIT).expect("an answer")
}

/// What the model answers `prompt` alone, as text.
fn answer(prompt: &str, n: usize) -> String {
    text_of(&solo(&Model::new(), &tokens_of(prompt).unwrap(), n))
}

#[test]
fn a_request_is_read_to_its_body() {
    let raw = b"POST /generate?max_tokens=8&deadline_ms=250&x HTTP/1.1\r\nHost: localhost\r\ncontent-length: 5\r\nX-Note:   hoi  \r\n\r\nhallo";
    let r = parse(raw).unwrap();
    assert_eq!((r.method.as_str(), r.path.as_str()), ("POST", "/generate"));
    assert_eq!(
        r.query,
        [
            ("max_tokens".to_owned(), "8".to_owned()),
            ("deadline_ms".to_owned(), "250".to_owned()),
            ("x".to_owned(), String::new()),
        ]
    );
    assert_eq!(r.param("max_tokens"), Some("8"));
    assert_eq!(r.param("y"), None);
    assert_eq!(r.headers.len(), 3);
    assert_eq!(r.header("Content-Length"), Some("5"), "names in any case");
    assert_eq!(r.header("x-note"), Some("hoi"), "values trimmed");
    assert_eq!(r.body, b"hallo");
    // Bare line feeds, no query, no body.
    let r = parse(b"GET /metrics HTTP/1.0\nAccept: */*\n\n").unwrap();
    assert_eq!(
        (r.path.as_str(), r.query.len(), r.body.len()),
        ("/metrics", 0, 0)
    );
}

#[test]
fn a_request_cut_anywhere_is_an_error() {
    let raw = b"POST /generate HTTP/1.1\r\nContent-Length: 4\r\n\r\nabcd";
    assert!(parse(raw).is_ok());
    assert!(matches!(parse(b""), Err(HttpError::Closed)));
    for cut in 1..raw.len() {
        assert!(
            parse(&raw[..cut]).is_err(),
            "cut after {cut} bytes it was read"
        );
    }
}

#[test]
fn what_is_not_http_is_malformed() {
    let long = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(9_000));
    let many: String = (0..65).map(|i| format!("H{i}: v\r\n")).collect();
    let many = format!("GET / HTTP/1.1\r\n{many}\r\n");
    for raw in [
        "GET /x\r\n\r\n",
        "GET /x HTTP/2\r\n\r\n",
        "GET /x HTTP/1.1 extra\r\n\r\n",
        "GET /x HTTP/1.1\r\nno colon here\r\n\r\n",
        "POST /x HTTP/1.1\r\nContent-Length: five\r\n\r\nhallo",
        "POST /x HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhallo\r\n0\r\n\r\n",
        long.as_str(),
        many.as_str(),
    ] {
        let first = raw.lines().next().unwrap_or("");
        assert!(
            matches!(parse(raw.as_bytes()), Err(HttpError::Malformed(_))),
            "{:.60} was not refused as malformed",
            first
        );
    }
}

#[test]
fn a_body_too_long_is_refused_before_it_is_read() {
    let raw = b"POST /generate HTTP/1.1\r\nContent-Length: 65537\r\n\r\n";
    assert!(matches!(parse(raw), Err(HttpError::TooLarge)));
    let fits = format!(
        "POST /g HTTP/1.1\r\nContent-Length: 65536\r\n\r\n{}",
        "a".repeat(65_536)
    );
    assert_eq!(parse(fits.as_bytes()).unwrap().body.len(), 65_536);
}

#[test]
fn a_response_is_written_exactly() {
    let r = Response::new(503, "busy\n").with_header("Retry-After", "1");
    assert_eq!(r.header("retry-after"), Some("1"));
    assert_eq!(r.text(), "busy\n");
    let mut out = Vec::new();
    r.write_to(&mut out).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "HTTP/1.1 503 Service Unavailable\r\nRetry-After: 1\r\nContent-Length: 5\r\nConnection: close\r\n\r\nbusy\n"
    );
    let mut out = Vec::new();
    Response::new(200, "").write_to(&mut out).unwrap();
    assert_eq!(
        out,
        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    for (status, phrase) in [
        (200, "OK"),
        (400, "Bad Request"),
        (404, "Not Found"),
        (405, "Method Not Allowed"),
        (413, "Content Too Large"),
        (429, "Too Many Requests"),
        (500, "Internal Server Error"),
        (503, "Service Unavailable"),
        (418, "Unknown"),
    ] {
        assert_eq!(reason(status), phrase);
    }
}

#[test]
fn a_response_is_read_by_its_length_or_to_the_end() {
    let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabcdef";
    let r = read_response(&mut BufReader::new(&raw[..])).unwrap();
    assert_eq!((r.status, r.body.as_slice()), (200, &b"abc"[..]));
    assert_eq!(r.header("connection"), Some("close"));
    let raw = b"HTTP/1.0 404 Not Found\r\n\r\nno such route\n";
    let r = read_response(&mut Cursor::new(&raw[..])).unwrap();
    assert_eq!((r.status, r.text().as_str()), (404, "no such route\n"));
    assert!(read_response(&mut Cursor::new(&b"HTTP/1.1 abc OK\r\n\r\n"[..])).is_err());
    assert!(matches!(
        read_response(&mut Cursor::new(&b""[..])),
        Err(HttpError::Closed)
    ));
}

#[test]
fn the_server_answers_what_the_model_answers_alone() {
    within("the server", || {
        let server = start(ServerConfig::default());
        assert!(server.addr().ip().is_loopback());
        let r = post(server.addr(), "/generate?max_tokens=8", "Hallo");
        assert_eq!(r.status, 200, "{}", r.text());
        assert_eq!(r.text(), answer("hallo", 8));
        let r = post(server.addr(), "/generate", "waar is het stadhuis?");
        assert_eq!(
            r.text(),
            answer("waar is het stadhuis?", 16),
            "16 tokens by default"
        );
        server.stop();
    });
}

#[test]
fn requests_batched_together_each_get_their_own_answer() {
    within("six clients at once", || {
        let server = start(ServerConfig::default());
        let addr = server.addr();
        let prompts = [
            "paspoort",
            "rijbewijs verlengen",
            "afval",
            "parkeren in de binnenstad",
            "hoi",
            "wanneer is de markt?",
        ];
        let answers: Vec<String> = std::thread::scope(|s| {
            let handles: Vec<_> = prompts
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    s.spawn(move || {
                        post(addr, &format!("/generate?max_tokens={}", 10 + i), p).text()
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for (i, (p, a)) in prompts.iter().zip(&answers).enumerate() {
            assert_eq!(a, &answer(p, 10 + i), "the answer to {p:?}");
        }
        server.stop();
    });
}

#[test]
fn every_route_has_its_status() {
    within("the routes", || {
        let server = start(ServerConfig::default());
        let addr = server.addr();
        let r = get(addr, "/generate");
        assert_eq!((r.status, r.header("Allow")), (405, Some("POST")));
        let r = post(addr, "/metrics", "");
        assert_eq!((r.status, r.header("Allow")), (405, Some("GET")));
        assert_eq!(get(addr, "/elders").status, 404);
        assert_eq!(
            post(addr, "/generate", "prijs: 5").status,
            400,
            "':' is not in the alphabet"
        );
        assert_eq!(post(addr, "/generate", "").status, 400, "an empty prompt");
        assert_eq!(post(addr, "/generate?max_tokens=0", "hoi").status, 400);
        assert_eq!(post(addr, "/generate?max_tokens=veel", "hoi").status, 400);
        assert_eq!(post(addr, "/generate?deadline_ms=-1", "hoi").status, 400);
        assert_eq!(
            post(addr, "/generate?max_tokens=2000", "hoi").status,
            413,
            "more than the context"
        );
        // Not HTTP at all.
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(WAIT)).unwrap();
        std::io::Write::write_all(&mut s, b"HALLO\r\n\r\n").unwrap();
        assert_eq!(read_response(&mut BufReader::new(s)).unwrap().status, 400);
        server.stop();
    });
}

#[test]
fn a_full_server_says_503_and_when_to_come_back() {
    within("a full server", || {
        let mut config = ServerConfig::default();
        config.queue.max_requests = 0;
        let server = start(config);
        for _ in 0..3 {
            let r = post(server.addr(), "/generate", "hoi");
            assert_eq!((r.status, r.header("Retry-After")), (503, Some("1")));
        }
        // No 200 yet: a count of 0 and no percentile lines.
        let text = get(server.addr(), "/metrics").text();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.contains(&"latency_us_count 0"), "{text}");
        assert!(
            lines.contains(&"responses_total{status=\"503\"} 3"),
            "{text}"
        );
        assert!(
            !lines.iter().any(|l| l.starts_with("latency_us{")),
            "a percentile of no answers in:\n{text}"
        );
        server.stop();
    });
}

#[test]
fn the_metrics_count_every_response() {
    within("the metrics", || {
        let server = start(ServerConfig::default());
        let addr = server.addr();
        for p in ["een", "twee", "drie"] {
            assert_eq!(post(addr, "/generate?max_tokens=4", p).status, 200);
        }
        assert_eq!(get(addr, "/nergens").status, 404);
        let r = get(addr, "/metrics");
        assert_eq!(r.status, 200);
        let text = r.text();
        let lines: Vec<&str> = text.lines().collect();
        for line in [
            "responses_total{status=\"200\"} 3",
            "responses_total{status=\"404\"} 1",
            "latency_us_count 3",
        ] {
            assert!(lines.contains(&line), "no line {line:?} in:\n{text}");
        }
        for name in [
            "queued_requests ",
            "running_sequences ",
            "blocks_used ",
            "latency_us{quantile=\"0.5\"} ",
            "latency_us{quantile=\"0.99\"} ",
        ] {
            assert!(
                lines.iter().any(|l| l.starts_with(name)),
                "no {name:?} in:\n{text}"
            );
        }
        server.stop();
    });
}

#[test]
fn a_stopped_server_listens_no_more() {
    within("stopping", || {
        let server = start(ServerConfig::default());
        let addr = server.addr();
        assert_eq!(post(addr, "/generate?max_tokens=2", "hoi").status, 200);
        // No other test takes a port from here on, so nothing but this
        // server can be listening on `addr`.
        let _alone = PORTS.write().unwrap_or_else(|e| e.into_inner());
        server.stop();
        // A connection that reaches only itself (the system chose `addr`
        // as its own end too) is no listener either.
        let listening = TcpStream::connect_timeout(&addr, WAIT)
            .is_ok_and(|s| s.local_addr().ok() != s.peer_addr().ok());
        assert!(!listening, "something still listens on {addr}");
    });
}

#[test]
fn a_constant_schedule_is_exact() {
    assert_eq!(constant_schedule(3.0, 1.0), [0, 333_333, 666_666]);
    assert_eq!(constant_schedule(4.0, 1.0), [0, 250_000, 500_000, 750_000]);
    assert_eq!(constant_schedule(2.0, 0.5), [0]);
    assert_eq!(constant_schedule(1_000.0, 0.01).len(), 10);
    assert_eq!(constant_schedule(50.0, 6.0).len(), 300);
}

#[test]
fn a_poisson_schedule_has_its_rate_and_its_seed() {
    let a = poisson_schedule(200.0, 10.0, 1);
    assert_eq!(
        a,
        poisson_schedule(200.0, 10.0, 1),
        "the same seed, the same schedule"
    );
    assert_ne!(a, poisson_schedule(200.0, 10.0, 2));
    assert!(a.windows(2).all(|w| w[0] <= w[1]));
    assert!(a.iter().all(|t| *t < 10 * SECOND));
    assert!(a[0] > 0, "the first request comes after the first gap");
    let n = a.len() as f64;
    assert!(
        (n - 2_000.0).abs() < 150.0,
        "{n} requests at 200 a second for 10 s"
    );
    // Exponential gaps: about 37% of them longer than the mean.
    let long = a.windows(2).filter(|w| w[1] - w[0] > 5_000).count() as f64;
    assert!(
        (long / n - (-1.0_f64).exp()).abs() < 0.04,
        "{long} gaps above the mean"
    );
}

#[test]
fn an_outcome_is_timed_from_when_it_should_have_gone() {
    let o = Outcome {
        intended: 1_000,
        sent: 9_000,
        done: 12_500,
        status: Some(200),
    };
    assert_eq!(o.latency(), 11_500);
}

#[test]
fn a_report_counts_and_formats() {
    let o = |latency: u64, status: Option<u16>| Outcome {
        intended: 0,
        sent: 0,
        done: latency,
        status,
    };
    let outcomes = [
        o(1_000, Some(200)),
        o(3_000, Some(200)),
        o(2_000, Some(200)),
        o(10, Some(503)),
        o(10, Some(429)),
        o(10, Some(500)),
        o(10, None),
    ];
    let r = report(&outcomes, None);
    assert_eq!((r.sent, r.ok, r.refused, r.failed), (7, 3, 2, 2));
    assert_eq!(r.latency.count(), 3, "only the 200s are timed");
    // 2 000 µs is reported by its bucket's top, 2 007; 3 000 is the max.
    assert_eq!(
        format_report(&r),
        "sent 7, ok 3, refused 2, failed 2\nok latency (ms): p50 2.007, p90 3.000, p99 3.000, p99.9 3.000, max 3.000\n"
    );
    let none = report(&[o(10, Some(503))], None);
    assert_eq!(
        format_report(&none),
        "sent 1, ok 0, refused 1, failed 0\nok latency (ms): none\n"
    );
    // Corrected: one answer that took 10.001 s at an interval of 10 ms.
    let corrected = report(&[o(10_001_000, Some(200))], Some(10_000));
    assert_eq!(corrected.latency.count(), 1_000);
    assert_eq!((corrected.sent, corrected.ok), (1, 1));
}

#[test]
fn the_open_loop_times_from_the_schedule_not_the_send() {
    within("the open loop", || {
        let server = start(ServerConfig::default());
        let target = Target {
            addr: server.addr(),
            prompt: "hoi".to_owned(),
            max_tokens: 3,
            timeout: WAIT,
        };
        // A generator that is 5 ms behind: every request goes at once, at
        // 5 000 µs on its clock, which stands still while it waits.
        let clock = VirtualClock::starting_at(5_000);
        let outcomes = run_open(&target, &[0, 1_000, 2_000], &clock);
        assert_eq!(outcomes.len(), 3);
        let latencies: Vec<u64> = outcomes.iter().map(Outcome::latency).collect();
        assert_eq!(latencies, [5_000, 4_000, 3_000]);
        assert!(
            outcomes
                .iter()
                .all(|o| o.sent == 5_000 && o.status == Some(200))
        );
        // On schedule: it waits on the clock, to 7 s, and sends then.
        let clock = VirtualClock::new();
        let outcomes = run_open(&target, &[0, 7 * SECOND], &clock);
        assert_eq!(clock.now(), 7 * SECOND);
        assert_eq!(
            outcomes.iter().map(|o| o.intended).collect::<Vec<_>>(),
            [0, 7 * SECOND]
        );
        assert_eq!(
            outcomes[1].latency(),
            0,
            "sent on time, on a clock that stood still"
        );
        server.stop();
    });
}

#[test]
fn the_open_loop_keeps_to_its_schedule_while_answers_are_slow() {
    within("an open loop against a slow server", || {
        // Every step of this server lasts a second (its pace), so no
        // answer comes before a second has passed since its request was
        // sent. Five requests are due 20 ms apart. An open loop sends all
        // five before the first answer can be in. A loop that waits for
        // an answer before the next send, or joins each sender's thread
        // before sleeping to the next time, sends the second only after
        // the first answer: a closed loop in disguise.
        //
        // The margins: the last send is due at 80 ms and the first answer
        // cannot come before 1 000 ms, so a right loop fails only if the
        // machine delays a send by more than 900 ms; a wrong one always
        // fails, because its second send comes after the first answer by
        // construction, however fast or slow the machine. The test takes
        // about 2 s, far within the 30 s limit.
        let config = ServerConfig {
            pace: Some(Cost { t0: SECOND, t1: 0 }),
            ..ServerConfig::default()
        };
        let server = start(config);
        let target = Target {
            addr: server.addr(),
            prompt: "hoi".to_owned(),
            max_tokens: 1,
            timeout: WAIT,
        };
        let schedule = [0, 20 * MS, 40 * MS, 60 * MS, 80 * MS];
        let outcomes = run_open(&target, &schedule, &RealClock::new());
        assert_eq!(outcomes.len(), 5);
        assert!(outcomes.iter().all(|o| o.status == Some(200)));
        assert!(
            outcomes.iter().all(|o| o.sent >= o.intended),
            "a request went before its time"
        );
        let last_send = outcomes.iter().map(|o| o.sent).max().unwrap();
        let first_answer = outcomes.iter().map(|o| o.done).min().unwrap();
        assert!(
            last_send < first_answer,
            "the last request went at {last_send} µs, after the first answer at {first_answer} µs: the sends followed the answers, not the schedule"
        );
        server.stop();
    });
}

/// The program of `src/main.rs`, as Cargo built it for these tests.
const PROGRAM: &str = env!("CARGO_BIN_EXE_batch-server");

/// Runs the program with `args`, which must succeed, and answers what it
/// printed. It takes ports of its own, and between fork and exec the child
/// holds copies of this process's listeners, so it runs under `PORTS` too.
fn program(args: &[&str]) -> String {
    let _taking = PORTS.read().unwrap_or_else(|e| e.into_inner());
    let out = std::process::Command::new(PROGRAM)
        .args(args)
        .output()
        .expect("the program runs");
    assert!(
        out.status.success(),
        "batch-server {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn every_command_of_the_program_takes_its_documented_flags() {
    // Every subcommand with every flag the comment at the top of
    // src/main.rs gives it, in the forms the README uses (a list of
    // slots, fractions of a millisecond), at values small enough that
    // the whole test takes a few seconds. A flag that two parts of the
    // program read in two different ways fails here.
    within("the program", || {
        let sim = program(&[
            "sim",
            "--requests",
            "6",
            "--min",
            "2",
            "--max",
            "5",
            "--prompt",
            "3",
            "--slots",
            "2",
            "--block-size",
            "4",
            "--seed",
            "3",
        ]);
        assert!(sim.contains("continuous saves"), "{sim}");
        let serve = program(&[
            "serve",
            "--port",
            "0",
            "--slots",
            "2",
            "--mode",
            "static",
            "--blocks",
            "64",
            "--block-size",
            "4",
            "--queue",
            "8",
            "--max-tokens",
            "4",
            "--deadline-ms",
            "100",
            "--stall-every-ms",
            "0",
            "--stall-ms",
            "0",
            "--step-ms",
            "0",
            "--seq-ms",
            "0",
            "--for",
            "0",
        ]);
        assert!(serve.starts_with("listening on 127.0.0.1:"), "{serve}");
        let curve = program(&[
            "curve",
            "--slots",
            "1,2",
            "--rates",
            "20,40",
            "--seconds",
            "0.2",
            "--step-ms",
            "2",
            "--seq-ms",
            "0.25",
        ]);
        assert_eq!(curve.lines().count(), 5, "a header and 4 lines:\n{curve}");
        let omission = program(&[
            "omission",
            "--rate",
            "20",
            "--seconds",
            "0.3",
            "--stall-ms",
            "50",
            "--step-ms",
            "2",
            "--seq-ms",
            "0.25",
        ]);
        assert!(omission.contains("closed loop, corrected"), "{omission}");
        let server = start(ServerConfig::default());
        let addr = server.addr().to_string();
        let open = program(&[
            "open",
            &addr,
            "--rate",
            "20",
            "--seconds",
            "0.2",
            "--poisson",
            "--seed",
            "1",
            "--prompt",
            "hoi",
            "--max-tokens",
            "2",
        ]);
        assert!(open.starts_with("sent "), "{open}");
        let closed = program(&[
            "closed",
            &addr,
            "--users",
            "2",
            "--requests",
            "2",
            "--interval-ms",
            "50",
            "--prompt",
            "hoi",
            "--max-tokens",
            "2",
        ]);
        assert!(
            closed.contains("corrected for an interval of 50 ms"),
            "{closed}"
        );
        server.stop();
    });
}

#[test]
fn the_closed_loop_sends_when_the_last_answer_is_in() {
    within("the closed loop", || {
        let server = start(ServerConfig::default());
        let target = Target {
            addr: server.addr(),
            prompt: "hoi".to_owned(),
            max_tokens: 2,
            timeout: WAIT,
        };
        assert_eq!(send_one(&target), Some(200));
        let clock = RealClock::new();
        let outcomes = run_closed(&target, 2, 3, &clock);
        assert_eq!(outcomes.len(), 6);
        assert!(
            outcomes
                .iter()
                .all(|o| o.intended == o.sent && o.status == Some(200))
        );
        assert!(outcomes.windows(2).all(|w| w[0].sent <= w[1].sent));
        assert_eq!(report(&outcomes, None).ok, 6);
        server.stop();
    });
}

#[test]
fn no_server_is_a_failure_not_a_hang() {
    within("a closed port", || {
        // A port that was free a moment ago and has no listener now: no
        // other test takes a port while this one runs.
        let _alone = PORTS.write().unwrap_or_else(|e| e.into_inner());
        let addr = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let target = Target {
            addr,
            prompt: "hoi".to_owned(),
            max_tokens: 2,
            timeout: Duration::from_secs(2),
        };
        assert_eq!(send_one(&target), None);
        let r = report(&run_open(&target, &[0, 0], &RealClock::new()), None);
        assert_eq!((r.sent, r.failed), (2, 2));
    });
}
