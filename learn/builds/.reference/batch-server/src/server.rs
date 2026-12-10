//! Milestone 7, part two: the server.
//!
//! A front over `std::net` on 127.0.0.1, and one **worker** thread that
//! owns the model, the pool and the scheduler of milestone 6. Each
//! connection is read on a short thread of its own, which hands a
//! generation request to the worker over a channel with a channel of its
//! own for the answer, and waits. The worker loops: it takes the requests
//! that have come, submits them, runs one step of the scheduler, and
//! answers each sequence that finished and each request that expired. So
//! requests that arrive while others generate join them at the next step.
//!
//! **Routes.**
//!
//! - `POST /generate?max_tokens=N&deadline_ms=D`: the body is the
//!   prompt, as text in the model's [`ALPHABET`]. `max_tokens` (default
//!   [`ServerConfig::max_tokens`]) must be a whole number from 1 up;
//!   `deadline_ms` (default [`ServerConfig::deadline`]) is how long the
//!   request may wait to start. The answer is 200 with the generated text
//!   as its body, exactly [`text_of`] of the tokens a solo run gives. A
//!   prompt that is empty, not UTF-8, or has a character outside the
//!   alphabet, or a bad parameter, is 400. A refusal is answered with
//!   [`Refusal::status`]: 413 for too large, 503 when busy or expired,
//!   with `Retry-After: 1` on a 503.
//! - `GET /metrics`: the counts, in Prometheus's text format, one
//!   `name value` a line. Among them, for every status the server has
//!   sent, `responses_total{status="200"} 3`; and `queued_requests`,
//!   `running_sequences`, `blocks_used`, `latency_us_count` (the 200s
//!   counted) and the percentiles of the latency of the 200s, from
//!   arrival to answer, in µs: `latency_us{quantile="0.99"} 1234`.
//!   Before the first 200 there is no percentile to give: the count is
//!   `latency_us_count 0` and there is no `latency_us{quantile=…}` line.
//! - The wrong method on either path is 405 with an `Allow` header
//!   naming the right one; any other path is 404; a request that cannot
//!   be read is 400, or 413 when its body is too long.
//!
//! Every response is counted before it is written, so a client that has
//! its answer finds it in `/metrics`. A `/metrics` response counts
//! itself after its body is made.
//!
//! **Arrival.** A request's `arrival` is stamped on the server's clock
//! by the worker, when it takes the request from its channel and submits
//! it; its deadline counts from then, and so does the latency `/metrics`
//! records, up to the end of the step that finished it.
//!
//! **Stopping.** Nothing here calls `thread::sleep` (waiting is the
//! clock's), yet the acceptor blocks in `accept`, and only a connection
//! wakes it. So `stop` sets a flag that the acceptor reads after each
//! connection, and then connects to the server's own address once, so
//! that `accept` returns and the acceptor sees the flag and ends. The
//! worker waits for requests with a timeout (`recv_timeout`) and looks
//! at the flag between waits.
//!
//! [`ALPHABET`]: crate::model::ALPHABET
//! [`text_of`]: crate::model::text_of
//! [`Refusal::status`]: crate::queue::Refusal::status

use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufReader};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::batch::Cost;
use crate::clock::{Clock, MS};
use crate::hist::Histogram;
use crate::http::{HttpError, HttpRequest, Response, read_request};
use crate::model::{Macs, Model, Token, text_of, tokens_of};
use crate::paged::BlockPool;
use crate::queue::{Queue, QueueConfig, Refusal, Request};
use crate::sched::{Mode, SchedConfig, Scheduler};

/// The generation route.
pub const GENERATE: &str = "/generate";
/// The metrics route.
pub const METRICS: &str = "/metrics";

/// A pause of the worker, to see what a stall does to the percentiles:
/// for `length` µs every `every` µs of the clock, the first after
/// `every`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stall {
    pub every: u64,
    pub length: u64,
}

/// What the server is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerConfig {
    /// Static or continuous, and the slots.
    pub sched: SchedConfig,
    /// The pool: its blocks and their slots.
    pub blocks: usize,
    pub block_size: usize,
    /// The queue's limits.
    pub queue: QueueConfig,
    /// The tokens to generate when a request does not say.
    pub max_tokens: usize,
    /// How long a request may wait to start when it does not say, in µs.
    pub deadline: Option<u64>,
    /// A stall to inject, if any.
    pub stall: Option<Stall>,
    /// If set, a step that computed b sequences lasts at least
    /// `pace.of(b)` µs: the lesson's t0 + t1 × b, standing in for what a
    /// step costs on a GPU, since this model's real steps take
    /// microseconds. A model, not a measurement.
    pub pace: Option<Cost>,
}

impl Default for ServerConfig {
    /// Continuous batching on 8 slots, 512 blocks of 16, a queue of 256
    /// requests and 64 Ki tokens, 16 tokens a request, no deadline, no
    /// stall, no pace.
    fn default() -> ServerConfig {
        ServerConfig {
            sched: SchedConfig {
                mode: Mode::Continuous,
                max_seqs: 8,
            },
            blocks: 512,
            block_size: 16,
            queue: QueueConfig {
                max_requests: 256,
                max_tokens: 64 * 1024,
                max_request_tokens: crate::model::MAX_CONTEXT,
                lifo_above: None,
            },
            max_tokens: 16,
            deadline: None,
            stall: None,
            pace: None,
        }
    }
}

/// A running server.
#[derive(Debug)]
pub struct Server {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Server {
    /// Binds 127.0.0.1:`port` (0 for any free port), starts the worker and
    /// the thread that accepts connections, and returns. Only `Server::stop`
    /// ends them.
    pub fn start(
        config: ServerConfig,
        model: Model,
        clock: Arc<dyn Clock>,
        port: u16,
    ) -> io::Result<Server> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let metrics = Arc::new(Mutex::new(Metrics::new(config.blocks)));
        let (jobs, inbox) = mpsc::channel();
        let worker = {
            let (stop, metrics, config) = (stop.clone(), metrics.clone(), config.clone());
            thread::Builder::new()
                .name("worker".to_owned())
                .spawn(move || work(config, model, clock, inbox, metrics, stop))?
        };
        let acceptor = {
            let stop = stop.clone();
            thread::Builder::new()
                .name("acceptor".to_owned())
                .spawn(move || accept(listener, config, jobs, metrics, stop))?
        };
        Ok(Server {
            addr,
            stop,
            threads: vec![worker, acceptor],
        })
    }

    /// Where it listens.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Stops accepting, ends the worker and waits for both threads: sets
    /// the flag, wakes the acceptor by connecting to [`Server::addr`]
    /// once, and joins.
    pub fn stop(self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the acceptor, blocked in `accept`.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_secs(1));
        for thread in self.threads {
            let _ = thread.join();
        }
    }
}

/// How long a connection waits on its socket, or for the worker.
const PATIENCE: Duration = Duration::from_secs(30);
/// How long the idle worker waits for a request before it looks at the
/// stop flag again.
const IDLE: Duration = Duration::from_millis(20);

/// A request for the worker, with where to send its answer.
struct Job {
    prompt: Vec<Token>,
    max_new: usize,
    deadline: Option<u64>,
    answer: Sender<Response>,
}

/// What `/metrics` shows.
struct Metrics {
    responses: BTreeMap<u16, u64>,
    latency: Histogram,
    queued: usize,
    running: usize,
    blocks_used: usize,
    blocks: usize,
}

impl Metrics {
    fn new(blocks: usize) -> Metrics {
        Metrics {
            responses: BTreeMap::new(),
            latency: Histogram::default(),
            queued: 0,
            running: 0,
            blocks_used: 0,
            blocks,
        }
    }

    fn text(&self) -> String {
        let mut out = String::new();
        for (status, n) in &self.responses {
            out.push_str(&format!("responses_total{{status=\"{status}\"}} {n}\n"));
        }
        out.push_str(&format!("queued_requests {}\n", self.queued));
        out.push_str(&format!("running_sequences {}\n", self.running));
        out.push_str(&format!("blocks_used {}\n", self.blocks_used));
        out.push_str(&format!("blocks_total {}\n", self.blocks));
        out.push_str(&format!("latency_us_count {}\n", self.latency.count()));
        for q in ["0.5", "0.9", "0.99", "0.999"] {
            let at = q.parse::<f64>().unwrap_or(0.0) * 100.0;
            if let Some(v) = self.latency.percentile(at) {
                out.push_str(&format!("latency_us{{quantile=\"{q}\"}} {v}\n"));
            }
        }
        out
    }
}

fn accept(
    listener: TcpListener,
    config: ServerConfig,
    jobs: Sender<Job>,
    metrics: Arc<Mutex<Metrics>>,
    stop: Arc<AtomicBool>,
) {
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = stream else { continue };
        let (config, jobs, metrics) = (config.clone(), jobs.clone(), metrics.clone());
        // A connection only parses a few lines and waits: a small stack.
        let _ = thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn(move || serve(stream, &config, &jobs, &metrics));
    }
}

/// One connection: read, answer, close.
fn serve(stream: TcpStream, config: &ServerConfig, jobs: &Sender<Job>, metrics: &Mutex<Metrics>) {
    let _ = stream.set_read_timeout(Some(PATIENCE));
    let _ = stream.set_write_timeout(Some(PATIENCE));
    let Ok(reader) = stream.try_clone() else {
        return;
    };
    let response = match read_request(&mut BufReader::new(reader)) {
        Ok(request) => route(&request, config, jobs, metrics),
        Err(HttpError::TooLarge) => Response::new(413, "the body is too long\n"),
        Err(HttpError::Malformed(what)) => Response::new(400, format!("{what}\n")),
        Err(HttpError::Closed | HttpError::Io(_)) => return,
    };
    if let Ok(mut m) = metrics.lock() {
        *m.responses.entry(response.status).or_default() += 1;
    }
    let mut stream = stream;
    let _ = response.write_to(&mut stream);
}

fn route(
    request: &HttpRequest,
    config: &ServerConfig,
    jobs: &Sender<Job>,
    metrics: &Mutex<Metrics>,
) -> Response {
    match (request.path.as_str(), request.method.as_str()) {
        (GENERATE, "POST") => generate(request, config, jobs),
        (GENERATE, _) => Response::new(405, "use POST\n").with_header("Allow", "POST"),
        (METRICS, "GET") => {
            let text = metrics.lock().map(|m| m.text()).unwrap_or_default();
            Response::new(200, text).with_header("Content-Type", "text/plain; version=0.0.4")
        }
        (METRICS, _) => Response::new(405, "use GET\n").with_header("Allow", "GET"),
        _ => Response::new(404, "no such route\n"),
    }
}

fn generate(request: &HttpRequest, config: &ServerConfig, jobs: &Sender<Job>) -> Response {
    let bad = |what: String| Response::new(400, format!("{what}\n"));
    let max_new = match request.param("max_tokens") {
        None => config.max_tokens,
        Some(n) => match n.parse::<usize>() {
            Ok(n) if n > 0 => n,
            _ => {
                return bad(format!(
                    "max_tokens must be a whole number from 1, not {n:?}"
                ));
            }
        },
    };
    let deadline = match request.param("deadline_ms") {
        None => config.deadline,
        Some(d) => match d.parse::<u64>() {
            Ok(d) => Some(d * MS),
            _ => return bad(format!("deadline_ms must be a whole number, not {d:?}")),
        },
    };
    let Ok(text) = std::str::from_utf8(&request.body) else {
        return bad("the prompt is not UTF-8".to_owned());
    };
    let prompt = match tokens_of(text) {
        Ok(prompt) if !prompt.is_empty() => prompt,
        Ok(_) => return bad("the prompt is empty".to_owned()),
        Err(c) => {
            return bad(format!(
                "the prompt has {c:?}, which is not in the alphabet"
            ));
        }
    };
    let (answer, wait) = mpsc::channel();
    let job = Job {
        prompt,
        max_new,
        deadline,
        answer,
    };
    if jobs.send(job).is_err() {
        return Response::new(503, "the server is stopping\n").with_header("Retry-After", "1");
    }
    wait.recv_timeout(PATIENCE)
        .unwrap_or_else(|_| Response::new(500, "no answer from the worker\n"))
}

fn refusal(refusal: Refusal) -> Response {
    let text = match refusal {
        Refusal::Invalid => "an empty prompt or nothing to generate\n".to_owned(),
        Refusal::TooLarge { tokens, limit } => {
            format!("{tokens} tokens, more than the limit of {limit}\n")
        }
        Refusal::Expired => "the deadline passed before the model was free\n".to_owned(),
        Refusal::QueueFull { limit } => format!("{limit} requests are waiting already\n"),
        Refusal::TooManyTokens { queued, limit } => {
            format!("{queued} tokens are waiting, the limit is {limit}\n")
        }
    };
    let response = Response::new(refusal.status(), text);
    if refusal.status() == 503 {
        response.with_header("Retry-After", "1")
    } else {
        response
    }
}

/// The worker: owns the model and the scheduler.
fn work(
    config: ServerConfig,
    model: Model,
    clock: Arc<dyn Clock>,
    inbox: Receiver<Job>,
    metrics: Arc<Mutex<Metrics>>,
    stop: Arc<AtomicBool>,
) {
    let pool = BlockPool::new(config.blocks, config.block_size);
    let mut scheduler = Scheduler::new(config.sched, pool, Queue::new(config.queue));
    let mut waiting: HashMap<u64, Sender<Response>> = HashMap::new();
    let mut next_id = 0;
    let mut next_stall = config.stall.map(|s| s.every);
    let mut macs = Macs::default();
    while !stop.load(Ordering::SeqCst) {
        let mut jobs = Vec::new();
        if scheduler.is_idle() {
            match inbox.recv_timeout(IDLE) {
                Ok(job) => jobs.push(job),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        jobs.extend(inbox.try_iter());
        for job in jobs {
            let now = clock.now();
            next_id += 1;
            let request = Request {
                id: next_id,
                prompt: job.prompt,
                max_new: job.max_new,
                arrival: now,
                deadline: job.deadline.map(|d| now + d),
            };
            match scheduler.submit(request, now) {
                Ok(()) => {
                    waiting.insert(next_id, job.answer);
                }
                Err(r) => {
                    let _ = job.answer.send(refusal(r));
                }
            }
        }
        if let (Some(at), Some(stall)) = (next_stall, config.stall)
            && clock.now() >= at
        {
            clock.sleep_until(clock.now() + stall.length);
            next_stall = Some(at + stall.every.max(1));
        }
        if scheduler.is_idle() {
            continue;
        }
        let start = clock.now();
        let step = scheduler.step(&model, start, &mut macs);
        if let Some(pace) = config.pace
            && step.computed() > 0
        {
            clock.sleep_until(start + pace.of(step.computed()));
        }
        let now = clock.now();
        let mut m = metrics.lock().unwrap_or_else(|e| e.into_inner());
        for done in step.finished {
            m.latency.record(now - done.request.arrival);
            if let Some(answer) = waiting.remove(&done.request.id) {
                let _ = answer.send(
                    Response::new(200, text_of(&done.tokens))
                        .with_header("Content-Type", "text/plain; charset=utf-8"),
                );
            }
        }
        for gone in step.expired {
            if let Some(answer) = waiting.remove(&gone.id) {
                let _ = answer.send(refusal(Refusal::Expired));
            }
        }
        m.queued = scheduler.waiting();
        m.running = scheduler.running().len();
        m.blocks_used = scheduler.pool().used_blocks();
    }
}
