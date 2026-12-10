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
        self.done.saturating_sub(self.intended)
    }
}

/// The send times of `rate` requests a second for `seconds`, in µs from
/// 0: request i at ⌊i × 10⁶ ÷ rate⌋, while that is before `seconds`.
///
/// # Panics
///
/// When `rate` is not above 0.
pub fn constant_schedule(rate: f64, seconds: f64) -> Vec<u64> {
    assert!(rate > 0.0, "a rate of {rate}");
    let end = seconds * SECOND as f64;
    (0_u64..)
        .map(|i| i as f64 * SECOND as f64 / rate)
        .take_while(|t| *t < end)
        .map(|t| t as u64)
        .collect()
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
    assert!(rate > 0.0, "a rate of {rate}");
    let mut rng = SplitMix64::new(seed);
    let end = seconds * SECOND as f64;
    let mut t = 0.0;
    let mut out = Vec::new();
    loop {
        t += -(1.0 - rng.unit()).ln() / rate * SECOND as f64;
        if t >= end {
            return out;
        }
        out.push(t as u64);
    }
}

/// Sends one `POST /generate?max_tokens=N` with the target's prompt and
/// returns the answer's status, or `None` if there was none in time.
pub fn send_one(target: &Target) -> Option<u16> {
    let path = format!("{GENERATE}?max_tokens={}", target.max_tokens);
    request(
        target.addr,
        "POST",
        &path,
        target.prompt.as_bytes(),
        target.timeout,
    )
    .ok()
    .map(|r| r.status)
}

/// The open loop: request i is sent when `clock` reaches `schedule[i]`
/// (at once if that has passed), on a thread of its own, without waiting
/// for any answer, and its outcome has `intended` = `schedule[i]`. Waits
/// for every answer, then returns the outcomes in the order of the
/// schedule.
pub fn run_open(target: &Target, schedule: &[u64], clock: &dyn Clock) -> Vec<Outcome> {
    let outcomes = Mutex::new(vec![None; schedule.len()]);
    thread::scope(|s| {
        for (i, intended) in schedule.iter().copied().enumerate() {
            clock.sleep_until(intended);
            let outcomes = &outcomes;
            let send = move || {
                let sent = clock.now();
                let status = send_one(target);
                let done = clock.now();
                let outcome = Outcome {
                    intended,
                    sent,
                    done,
                    status,
                };
                outcomes.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(outcome);
            };
            // A sender only waits: a small stack, so hundreds stay small.
            if thread::Builder::new()
                .stack_size(128 * 1024)
                .spawn_scoped(s, send)
                .is_err()
            {
                let failed = Outcome {
                    intended,
                    sent: clock.now(),
                    done: clock.now(),
                    status: None,
                };
                outcomes.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(failed);
            }
        }
    });
    outcomes
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .into_iter()
        .flatten()
        .collect()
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
    let outcomes = Mutex::new(Vec::with_capacity(users * requests_each));
    thread::scope(|s| {
        for _ in 0..users {
            let outcomes = &outcomes;
            s.spawn(move || {
                for _ in 0..requests_each {
                    let sent = clock.now();
                    let status = send_one(target);
                    let done = clock.now();
                    outcomes
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(Outcome {
                            intended: sent,
                            sent,
                            done,
                            status,
                        });
                }
            });
        }
    });
    let mut out = outcomes.into_inner().unwrap_or_else(|e| e.into_inner());
    out.sort_by_key(|o| (o.sent, o.done));
    out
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
    let mut out = Report {
        sent: outcomes.len() as u64,
        ok: 0,
        refused: 0,
        failed: 0,
        latency: Histogram::default(),
    };
    for outcome in outcomes {
        match outcome.status {
            Some(200) => {
                out.ok += 1;
                match expected_interval {
                    Some(i) => out.latency.record_corrected(outcome.latency(), i),
                    None => out.latency.record(outcome.latency()),
                }
            }
            Some(429 | 503) => out.refused += 1,
            _ => out.failed += 1,
        }
    }
    out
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
    let head = format!(
        "sent {}, ok {}, refused {}, failed {}\n",
        report.sent, report.ok, report.refused, report.failed
    );
    let h = &report.latency;
    let ms = |us: Option<u64>| {
        let us = us.unwrap_or(0);
        format!("{}.{:03}", us / 1000, us % 1000)
    };
    if h.is_empty() {
        return head + "ok latency (ms): none\n";
    }
    head + &format!(
        "ok latency (ms): p50 {}, p90 {}, p99 {}, p99.9 {}, max {}\n",
        ms(h.percentile(50.0)),
        ms(h.percentile(90.0)),
        ms(h.percentile(99.0)),
        ms(h.percentile(99.9)),
        ms(h.max())
    )
}
