//! Milestone 5: the dynamic batcher, over a clock.
//!
//! The lesson *Batching: static, dynamic, continuous* models a pass of
//! the model on a batch of b as t(b) = t0 + t1 × b: a fixed part and a
//! part for each request. A batch of 8 takes far less than 8 passes of
//! one, so a server batches; but waiting to fill a batch costs the first
//! request its time. A **dynamic batcher**, as Triton's
//! `max_batch_size` and `max_queue_delay_microseconds` set it, sends a
//! batch when the model is free and either
//!
//! - `max_batch` requests are waiting: the oldest `max_batch` go, or
//! - the oldest waiting request has waited `max_delay`: all that wait go,
//!   at most `max_batch`.
//!
//! With a delay of 0, a free model takes what is waiting at once.
//!
//! The batcher keeps its requests in a [`Queue`] of milestone 4, so
//! admission and deadlines are that queue's: an expired request is never
//! put in a batch.
//!
//! [`replay`] runs arrivals through a batcher and a model whose pass takes
//! t(b), on a [`Clock`]. It decides when things happen by asking the
//! clock to wait for the next event (an arrival, the model coming free,
//! or the oldest request's delay running out), so on a [`VirtualClock`]
//! a replay is exact and instant, and the tests fix which requests form
//! which batch at which microsecond.
//!
//! [`VirtualClock`]: crate::clock::VirtualClock

use crate::clock::Clock;
use crate::queue::{Queue, Refusal, Request};

/// The batcher's two settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchConfig {
    /// The largest batch.
    pub max_batch: usize,
    /// How long the oldest request may wait for a batch to fill, in µs.
    pub max_delay: u64,
}

/// A queue and the rule for taking batches from it.
#[derive(Clone, Debug)]
pub struct Batcher {
    queue: Queue,
    config: BatchConfig,
}

impl Batcher {
    /// A batcher over `queue`.
    ///
    /// # Panics
    ///
    /// When `max_batch` is 0.
    pub fn new(queue: Queue, config: BatchConfig) -> Batcher {
        assert!(config.max_batch > 0, "a batch of at most 0");
        Batcher { queue, config }
    }

    /// Lets `request` in at `now`, by the queue's rules.
    pub fn push(&mut self, request: Request, now: u64) -> Result<(), Refusal> {
        self.queue.push(request, now)
    }

    /// The requests waiting.
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Whether none is waiting.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// The instant at which [`Batcher::poll`] would send a batch if
    /// nothing else arrived: `now` when a full batch waits, the oldest
    /// request's arrival plus `max_delay` otherwise, `None` when none
    /// waits. Expired requests are set aside first.
    pub fn due(&mut self, now: u64) -> Option<u64> {
        self.queue.expire(now);
        let oldest = self.queue.oldest()?;
        if self.queue.len() >= self.config.max_batch {
            Some(now)
        } else {
            Some(oldest.arrival + self.config.max_delay)
        }
    }

    /// Called when the model is free at `now`: the next batch, in the
    /// order the queue gives them, if the rule above sends one.
    pub fn poll(&mut self, now: u64) -> Option<Vec<Request>> {
        let due = self.due(now)?;
        if due > now {
            return None;
        }
        let mut batch = Vec::new();
        while batch.len() < self.config.max_batch {
            match self.queue.pop(now) {
                Some(request) => batch.push(request),
                None => break,
            }
        }
        Some(batch)
    }

    /// The requests set aside as expired since the last call.
    pub fn take_expired(&mut self) -> Vec<Request> {
        self.queue.take_expired()
    }
}

/// The model's time for a pass on a batch of b: t0 + t1 × b, in µs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cost {
    pub t0: u64,
    pub t1: u64,
}

impl Cost {
    /// t(b).
    pub fn of(&self, batch: usize) -> u64 {
        self.t0 + self.t1 * batch as u64
    }
}

/// One batch sent to the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dispatch {
    /// When the pass started.
    pub start: u64,
    /// When it ended: `start` plus t(b).
    pub end: u64,
    /// The requests in it, in the order the batcher gave them.
    pub ids: Vec<u64>,
}

/// What a replay did with every request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replay {
    /// The batches, in the order they were sent.
    pub dispatches: Vec<Dispatch>,
    /// The requests refused on arrival, with why.
    pub refused: Vec<(u64, Refusal)>,
    /// The requests that expired while they waited, in the order they
    /// were set aside.
    pub expired: Vec<u64>,
}

/// Runs `arrivals` (sorted by arrival) through `batcher` and a model
/// whose pass on a batch of b takes `cost.of(b)`, on `clock`.
///
/// A request is pushed at the instant it arrives. The model is free from
/// the start and again at the end of each pass. Whenever it is free, the
/// batcher is polled; then the clock waits for the next event: the next
/// arrival, the end of the pass, or (with the model free) the instant
/// [`Batcher::due`] gives. Arrivals at an instant are pushed before the
/// batcher is polled at that instant.
///
/// The clock may start after some arrivals. Those are pushed at the
/// clock's first instant, all together, and keep their own `arrival`:
/// their delay counts from when they arrived and may be up already, so
/// the batch can go at once (one whose deadline has passed by then is
/// refused as expired).
///
/// The replay ends when no arrival is left and no request waits. It
/// returns as soon as the last batch is sent (or the last request is
/// refused or set aside), and does not wait for that batch's pass to
/// end: the clock is left at the last batch's start, not moved on to its
/// end.
///
/// # Panics
///
/// When `arrivals` are not sorted by arrival.
pub fn replay(
    clock: &dyn Clock,
    mut batcher: Batcher,
    arrivals: Vec<Request>,
    cost: Cost,
) -> Replay {
    assert!(
        arrivals.windows(2).all(|w| w[0].arrival <= w[1].arrival),
        "the arrivals are not sorted"
    );
    let mut out = Replay::default();
    let mut arrivals = arrivals.into_iter().peekable();
    let mut free_at = 0;
    loop {
        let now = clock.now();
        while let Some(request) = arrivals.next_if(|r| r.arrival <= now) {
            let id = request.id;
            if let Err(refusal) = batcher.push(request, now) {
                out.refused.push((id, refusal));
            }
        }
        let batch = if now >= free_at {
            batcher.poll(now)
        } else {
            None
        };
        out.expired
            .extend(batcher.take_expired().into_iter().map(|r| r.id));
        if let Some(batch) = batch {
            let end = now + cost.of(batch.len());
            out.dispatches.push(Dispatch {
                start: now,
                end,
                ids: batch.iter().map(|r| r.id).collect(),
            });
            free_at = end;
            continue;
        }
        let mut wake = arrivals.peek().map(|r| r.arrival);
        let ready = if now < free_at {
            (!batcher.is_empty()).then_some(free_at)
        } else {
            batcher.due(now)
        };
        out.expired
            .extend(batcher.take_expired().into_iter().map(|r| r.id));
        if let Some(t) = ready {
            wake = Some(wake.map_or(t, |w| w.min(t)));
        }
        match wake {
            Some(t) => clock.sleep_until(t),
            None => return out,
        }
    }
}
