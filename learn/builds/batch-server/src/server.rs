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
    // What it holds is yours to choose: its address, a way to tell its
    // threads to stop, and their handles.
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
        todo!()
    }

    /// Where it listens.
    pub fn addr(&self) -> SocketAddr {
        todo!()
    }

    /// Stops accepting, ends the worker and waits for both threads: sets
    /// the flag, wakes the acceptor by connecting to [`Server::addr`]
    /// once, and joins.
    pub fn stop(self) {
        todo!()
    }
}
