//! Milestone 7, part three: a load generator that does not lie.
//!
//! The lesson *Load testing and capacity planning* has the trap: a
//! generator that waits for each answer before it sends the next stops
//! sending when the server stalls, and so leaves out exactly the requests
//! that would have looked bad. **Coordinated omission.** Its two repairs
//! are both here.
//!
//! - **Open loop**: [`run_open`] sends every request at its time on a
//!   schedule, whatever the answers do, each on a thread of its own, and
//!   times it from when it **should** have gone. A request sent late
//!   because the generator fell behind carries its lateness in its
//!   latency.
//! - **Closed loop**: [`run_closed`] has users that each send, wait for
//!   the answer, and send again. Its latencies are from the send. Pass an
//!   expected interval to [`report`] and it records them corrected, with
//!   [`Histogram::record_corrected`] of milestone 1.
//!
//! Schedules: [`constant_schedule`] sends every 1 ÷ rate seconds;
//! [`poisson_schedule`] draws the gaps from an exponential distribution
//! with that mean, as arrivals from many independent clients come.

use std::net::SocketAddr;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use crate::clock::{Clock, SECOND};
use crate::hist::Histogram;
use crate::http::request;
use crate::model::SplitMix64;
use crate::server::GENERATE;

/// Where to send and what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub addr: SocketAddr,
    /// The prompt, as text.
    pub prompt: String,
    pub max_tokens: usize,
    /// The longest any one request may take, connecting included.
    pub timeout: Duration,
}

/// One request's fate, in the generator's clock's µs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// When it should have been sent.
    pub intended: u64,
    /// When it was sent.
    pub sent: u64,
    /// When its answer was in, or the attempt failed.
    pub done: u64,
    /// The status of the answer; `None` when there was no answer.
    pub status: Option<u16>,
}

impl Outcome {
    /// Its latency: from when it should have been sent to its answer.
    pub fn latency(&self) -> u64 {
        todo!()
    }
}

/// The send times of `rate` requests a second for `seconds`, in µs from
/// 0: request i at ⌊i × 10⁶ ÷ rate⌋, while that is before `seconds`.
///
/// # Panics
///
/// When `rate` is not above 0.
pub fn constant_schedule(rate: f64, seconds: f64) -> Vec<u64> {
    todo!()
}

/// Send times of a Poisson process of `rate` a second for `seconds`, from
/// [`SplitMix64`] seeded with `seed`: the first at the first gap, each
/// gap −ln(1 − u) ÷ rate seconds for u from [`SplitMix64::unit`]. The
/// gaps are added up in `f64` µs, and each running time is rounded down
/// to the µs, not each gap: request i is at ⌊gap₁ + … + gapᵢ⌋, while that
/// sum is before `seconds`. The same seed gives the same schedule.
///
/// # Panics
///
/// When `rate` is not above 0.
pub fn poisson_schedule(rate: f64, seconds: f64, seed: u64) -> Vec<u64> {
    todo!()
}

/// Sends one `POST /generate?max_tokens=N` with the target's prompt and
/// returns the answer's status, or `None` if there was none in time.
pub fn send_one(target: &Target) -> Option<u16> {
    todo!()
}

/// The open loop: request i is sent when `clock` reaches `schedule[i]`
/// (at once if that has passed), on a thread of its own, without waiting
/// for any answer, and its outcome has `intended` = `schedule[i]`. Waits
/// for every answer, then returns the outcomes in the order of the
/// schedule.
pub fn run_open(target: &Target, schedule: &[u64], clock: &dyn Clock) -> Vec<Outcome> {
    todo!()
}

/// The closed loop: `users` threads, each sending `requests_each`
/// requests one after another, each when the answer to the last is in.
/// Each outcome has `intended` = `sent`: a closed loop has no schedule.
/// Returns them sorted by `sent`.
pub fn run_closed(
    target: &Target,
    users: usize,
    requests_each: usize,
    clock: &dyn Clock,
) -> Vec<Outcome> {
    todo!()
}

/// What a run comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// Requests sent.
    pub sent: u64,
    /// Answered 200.
    pub ok: u64,
    /// Answered 429 or 503: the server said it was busy.
    pub refused: u64,
    /// Every other answer, and no answer.
    pub failed: u64,
    /// The latencies of the 200s only, by [`Outcome::latency`].
    pub latency: Histogram,
}

/// Counts `outcomes`, and records the latency of each 200 in a
/// [`Histogram::default`], corrected with
/// [`Histogram::record_corrected`] when `expected_interval` is given.
pub fn report(outcomes: &[Outcome], expected_interval: Option<u64>) -> Report {
    todo!()
}

/// The report as two lines, the times in ms with three decimals:
///
/// ```text
/// sent 10, ok 8, refused 1, failed 1
/// ok latency (ms): p50 1.023, p90 2.047, p99 3.071, p99.9 3.071, max 3.071
/// ```
///
/// With no 200 the second line is `ok latency (ms): none`.
pub fn format_report(report: &Report) -> String {
    todo!()
}
