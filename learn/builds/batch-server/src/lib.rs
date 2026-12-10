//! An inference server for a small text-generation model, from the
//! histogram that measures it to the HTTP front that serves it.
//!
//! The model is given ([`model`]): a tiny decoder with fixed weights that
//! generates nonsense, the same on every run, to the bit. So is time
//! ([`clock`]): a trait with a real clock and a virtual one, on which
//! every scheduling test runs exactly. The modules you write are the
//! server around them, in the order of the milestones (see `README.md`):
//!
//! 1. [`hist`]: a latency histogram with log-linear buckets and a stated
//!    error, merging, percentiles, and the correction for coordinated
//!    omission.
//! 2. [`kv`]: generation with a key-value cache, token for token equal to
//!    the model's generation without one, at the lesson's counts.
//! 3. [`paged`]: the cache in blocks with block tables, reference counts,
//!    forks and copy-on-write.
//! 4. [`queue`]: a bounded queue with deadlines and admission by tokens,
//!    and typed refusals.
//! 5. [`batch`]: a dynamic batcher with a maximum batch and a maximum
//!    delay, replayed on a clock.
//! 6. [`sched`]: continuous batching over the paged cache, with
//!    preemption, every sequence equal to a solo run.
//! 7. [`http`], [`server`] and [`load`]: an HTTP/1.1 front with a worker
//!    thread that owns the model, and an open-loop load generator that
//!    times every request from when it should have gone.
//!
//! The program in `src/main.rs` is given too: it serves, loads and
//! simulates, on your modules, for the measurements.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`). Threads, channels, sockets and
//! arithmetic are all it needs.

// A parameter of a `todo!()` body is unused until you write the body, and
// so are the imports the bodies will need. Delete these lines when the
// last `todo!` is gone.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod batch;
pub mod clock;
pub mod hist;
pub mod http;
pub mod kv;
pub mod load;
pub mod model;
pub mod paged;
pub mod queue;
pub mod sched;
pub mod server;

pub use batch::{BatchConfig, Batcher, Cost, Dispatch, Replay, replay};
pub use clock::{Clock, MS, RealClock, SECOND, VirtualClock};
pub use hist::{DEFAULT_SUB_BITS, Histogram};
pub use http::{HttpError, HttpRequest, Response, read_request, read_response, reason, request};
pub use kv::{KvCache, decode, generate, prefill};
pub use load::{
    Outcome, Report, Target, constant_schedule, format_report, poisson_schedule, report,
    run_closed, run_open, send_one,
};
pub use model::{Logits, Macs, Model, Token, Vector, greedy, text_of, tokens_of};
pub use paged::{BlockPool, BlockTable, OutOfBlocks, decode_paged, prefill_paged};
pub use queue::{Queue, QueueConfig, Refusal, Request};
pub use sched::{Finished, Mode, SchedConfig, Scheduler, Step};
pub use server::{GENERATE, METRICS, Server, ServerConfig, Stall};
