//! serve: Drukte's forecast server in small, on 127.0.0.1 only.
//!
//! One thread accepts connections and reads each request. `/metrics` and
//! `/fault` it answers itself. A `/forecast` it puts at the back of a
//! bounded queue, or, when the queue is full, refuses at once with 503.
//! A fixed pool of workers takes the oldest request, waits out its service
//! time (a draw from the exponential distribution, standing for the work),
//! and answers. Every answer to a forecast is counted by its status code,
//! with its time from arrival to answer, in the metrics.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use capstone_lab::{BOUNDS, PORT, Rng, arg};

/// Check-ins an hour at a station of average size, for each hour of a weekday.
const DAY: [f64; 24] = [
    2.0, 1.0, 1.0, 1.0, 3.0, 9.0, 30.0, 61.0, 55.0, 31.0, 22.0, 20.0, 22.0, 22.0, 24.0, 30.0, 46.0,
    58.0, 40.0, 25.0, 18.0, 12.0, 8.0, 4.0,
];
/// A station's size against the average: one of eight, by its number.
const SIZE: [f64; 8] = [0.5, 0.8, 1.0, 1.2, 0.6, 1.5, 0.9, 2.0];
/// The status codes a forecast can be answered with.
const CODES: [u16; 4] = [200, 400, 500, 503];

/// A forecast waiting for a worker.
struct Job {
    stream: TcpStream,
    arrived: Instant,
    station: u32,
    hour: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Fault {
    Slow,
    Error,
    Stop,
}

/// For each status code: answers, the histogram's counts, the seconds summed.
#[derive(Default)]
struct Metrics {
    answers: [u64; CODES.len()],
    buckets: [[u64; BOUNDS.len()]; CODES.len()],
    seconds: [f64; CODES.len()],
}

struct Shared {
    queue: Mutex<VecDeque<Job>>,
    waiting: Condvar,
    bound: usize,
    mean: f64,
    rng: Mutex<Rng>,
    metrics: Mutex<Metrics>,
    fault: Mutex<Option<(Fault, Instant)>>,
}

impl Shared {
    /// The fault in force now, with the instant it ends.
    fn fault(&self) -> Option<(Fault, Instant)> {
        let fault = *self.fault.lock().unwrap();
        fault.filter(|(_, end)| Instant::now() < *end)
    }

    /// Answer a forecast and count it, timed from its arrival.
    fn answer(&self, mut stream: TcpStream, arrived: Instant, code: u16, body: &str) {
        let extra = if code == 503 {
            "Retry-After: 1\r\n"
        } else {
            ""
        };
        reply(&mut stream, code, "application/json", extra, body);
        drop(stream);
        let seconds = arrived.elapsed().as_secs_f64();
        let c = CODES.iter().position(|k| *k == code).unwrap();
        let mut m = self.metrics.lock().unwrap();
        m.answers[c] += 1;
        m.seconds[c] += seconds;
        for (b, bound) in BOUNDS.iter().enumerate() {
            if seconds <= *bound {
                m.buckets[c][b] += 1;
            }
        }
    }

    /// The metrics in Prometheus's text format, version 0.0.4.
    fn metrics_text(&self) -> String {
        let m = self.metrics.lock().unwrap();
        let seen: Vec<usize> = (0..CODES.len()).filter(|c| m.answers[*c] > 0).collect();
        let mut out = String::from(
            "# HELP drukte_requests_total Forecast requests answered, by status code.\n\
             # TYPE drukte_requests_total counter\n",
        );
        for &c in &seen {
            out += &format!(
                "drukte_requests_total{{code=\"{}\"}} {}\n",
                CODES[c], m.answers[c]
            );
        }
        out += "# HELP drukte_request_duration_seconds Time from a request's arrival to its answer.\n\
                # TYPE drukte_request_duration_seconds histogram\n";
        for &c in &seen {
            let code = CODES[c];
            for (b, bound) in BOUNDS.iter().enumerate() {
                let n = m.buckets[c][b];
                out += &format!(
                    "drukte_request_duration_seconds_bucket{{code=\"{code}\",le=\"{bound}\"}} {n}\n"
                );
            }
            let n = m.answers[c];
            out += &format!(
                "drukte_request_duration_seconds_bucket{{code=\"{code}\",le=\"+Inf\"}} {n}\n"
            );
            out += &format!(
                "drukte_request_duration_seconds_sum{{code=\"{code}\"}} {:.4}\n",
                m.seconds[c]
            );
            out += &format!("drukte_request_duration_seconds_count{{code=\"{code}\"}} {n}\n");
        }
        let queued = self.queue.lock().unwrap().len();
        out += "# HELP drukte_queue_length Forecast requests waiting for a worker.\n\
                # TYPE drukte_queue_length gauge\n";
        out += &format!("drukte_queue_length {queued}\n");
        out
    }
}

/// Write one HTTP/1.1 response and say the connection ends with it.
fn reply(stream: &mut TcpStream, code: u16, kind: &str, extra: &str, body: &str) {
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Service Unavailable",
    };
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

/// The value of `name` in a query string such as `station=112&hour=8`.
fn param<T: std::str::FromStr>(query: &str, name: &str) -> Option<T> {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
        .and_then(|v| v.parse().ok())
}

/// A worker: take the oldest request, wait its service time, answer.
fn work(s: &Shared) {
    loop {
        let job = {
            let mut queue = s.queue.lock().unwrap();
            loop {
                match queue.pop_front() {
                    Some(job) => break job,
                    None => queue = s.waiting.wait(queue).unwrap(),
                }
            }
        };
        let fault = s.fault().map(|(kind, _)| kind);
        if fault == Some(Fault::Error) {
            s.answer(
                job.stream,
                job.arrived,
                500,
                "{\"error\": \"injected fault\"}",
            );
            continue;
        }
        let mut seconds = s.rng.lock().unwrap().exponential(s.mean);
        if fault == Some(Fault::Slow) {
            seconds += 0.3;
        }
        thread::sleep(Duration::from_secs_f64(seconds));
        let (station, hour) = (job.station, job.hour);
        let weekend = if hour >= 120 { 0.6 } else { 1.0 };
        let checkins = DAY[hour as usize % 24] * SIZE[station as usize % 8] * weekend;
        let body = format!(
            "{{\"station\": {station}, \"hour_of_week\": {hour}, \"checkins\": {checkins:.1}, \"model\": \"lab-1\"}}"
        );
        s.answer(job.stream, job.arrived, 200, &body);
    }
}

/// Read one request and route it.
fn handle(s: &Shared, mut stream: TcpStream, arrived: Instant, started: Instant) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
    let mut buf = [0u8; 2048];
    let mut len = 0;
    while !buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf[len..]) {
            Ok(0) | Err(_) => return,
            Ok(n) => len += n,
        }
        if len == buf.len() {
            return;
        }
    }
    let text = String::from_utf8_lossy(&buf[..len]);
    let target = text.split(' ').nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    match path {
        "/forecast" => match (param::<u32>(query, "station"), param::<u32>(query, "hour")) {
            (Some(station), Some(hour)) if station < 400 && hour < 168 => {
                let mut queue = s.queue.lock().unwrap();
                if queue.len() >= s.bound {
                    drop(queue);
                    s.answer(stream, arrived, 503, "{\"error\": \"overloaded\"}");
                } else {
                    queue.push_back(Job {
                        stream,
                        arrived,
                        station,
                        hour,
                    });
                    s.waiting.notify_one();
                }
            }
            _ => s.answer(
                stream,
                arrived,
                400,
                "{\"error\": \"station 0-399, hour 0-167\"}",
            ),
        },
        "/metrics" => {
            let kind = "text/plain; version=0.0.4; charset=utf-8";
            reply(&mut stream, 200, kind, "", &s.metrics_text());
        }
        "/fault" => {
            let kind = match param::<String>(query, "kind").as_deref() {
                Some("slow") => Some(Fault::Slow),
                Some("error") => Some(Fault::Error),
                Some("stop") => Some(Fault::Stop),
                _ => None,
            };
            let seconds = param::<u64>(query, "seconds").filter(|s| (1..=60).contains(s));
            let (Some(kind), Some(seconds)) = (kind, seconds) else {
                let help = "use /fault?kind=slow|error|stop&seconds=1..60\n";
                return reply(&mut stream, 400, "text/plain", "", help);
            };
            *s.fault.lock().unwrap() = Some((kind, arrived + Duration::from_secs(seconds)));
            let name = param::<String>(query, "kind").unwrap_or_default();
            let at = arrived.duration_since(started).as_secs_f64();
            println!("{at:.1} s: fault {name} for {seconds} s");
            reply(
                &mut stream,
                200,
                "text/plain",
                "",
                &format!("fault {name} for {seconds} s\n"),
            );
        }
        _ => reply(&mut stream, 404, "text/plain", "", "not found\n"),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let port = arg(&args, "--port", PORT);
    let workers = arg(&args, "--workers", 2usize).max(1);
    let bound = arg(&args, "--queue", 20usize);
    let mean_ms = arg(&args, "--mean-ms", 20.0f64);
    let seed = arg(&args, "--seed", 1u64);
    let s: &'static Shared = Box::leak(Box::new(Shared {
        queue: Mutex::new(VecDeque::new()),
        waiting: Condvar::new(),
        bound,
        mean: mean_ms / 1000.0,
        rng: Mutex::new(Rng::new(seed)),
        metrics: Mutex::new(Metrics::default()),
        fault: Mutex::new(None),
    }));
    let address = format!("127.0.0.1:{port}");
    let bind = || {
        TcpListener::bind(&address).unwrap_or_else(|e| {
            eprintln!("cannot listen on {address}: {e}");
            std::process::exit(1);
        })
    };
    let mut listener = bind();
    println!(
        "serve on {address}: {workers} workers, a queue of {bound}, service times exponential with a mean of {mean_ms} ms, seed {seed}"
    );
    for _ in 0..workers {
        thread::spawn(move || work(s));
    }
    let started = Instant::now();
    loop {
        if let Some((Fault::Stop, end)) = s.fault() {
            drop(listener);
            thread::sleep(end.saturating_duration_since(Instant::now()));
            listener = bind();
            let at = started.elapsed().as_secs_f64();
            println!("{at:.1} s: listening again");
        }
        if let Ok((stream, _)) = listener.accept() {
            handle(s, stream, Instant::now(), started);
        }
    }
}
