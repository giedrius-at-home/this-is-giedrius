//! Milestone 4: the queue, with admission and deadlines.
//!
//! The lesson *Queues, admission and backpressure* says what a server
//! under more load than it can serve must do with the excess: refuse it
//! at once and cheaply, before it costs anything, and never spend the
//! model on a request whose client has given up. This queue does both.
//!
//! **Admission.** [`Queue::push`] lets a request in or refuses it with a
//! typed [`Refusal`], checked in this order:
//!
//! 1. [`Refusal::Invalid`]: an empty prompt or a `max_new` of 0;
//! 2. [`Refusal::TooLarge`]: its tokens (prompt plus `max_new`) are more
//!    than `max_request_tokens`, so it could never be served;
//! 3. [`Refusal::Expired`]: its deadline has passed already;
//! 4. [`Refusal::QueueFull`]: `max_requests` are waiting;
//! 5. [`Refusal::TooManyTokens`]: the tokens waiting and its own would be
//!    more than `max_tokens`. This is admission by tokens: a request is
//!    charged its prompt and the most output it may ask for, the most
//!    cache it can come to need.
//!
//! Before it judges, `push` sets aside every waiting request that has
//! expired: a queue full of requests nobody waits for must not refuse a
//! live one.
//!
//! **Deadlines.** A request with deadline d has expired at `now` when
//! now > d. An expired request never leaves the queue by [`Queue::pop`]:
//! it is set aside, and [`Queue::take_expired`] hands the set-aside ones
//! over, in the order they arrived, so that the server can answer them.
//!
//! **Order.** First in, first out. As a stretch, **LIFO under overload**:
//! with `lifo_above` set to k, while more than k are waiting `pop` takes
//! the newest, whose client is the likeliest to be still there.

use std::collections::VecDeque;

use crate::model::Token;

/// One generation request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// Its number, given by whoever made it.
    pub id: u64,
    /// The prompt's tokens.
    pub prompt: Vec<Token>,
    /// The tokens to generate.
    pub max_new: usize,
    /// When it arrived, in the clock's microseconds.
    pub arrival: u64,
    /// The last instant at which it may still start, if it has one.
    pub deadline: Option<u64>,
}

impl Request {
    /// What admission charges it: its prompt and `max_new`.
    pub fn tokens(&self) -> usize {
        todo!()
    }

    /// Whether it has expired at `now`: now is after its deadline.
    pub fn expired(&self, now: u64) -> bool {
        todo!()
    }
}

/// Why a request was not let in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// An empty prompt, or nothing to generate.
    Invalid,
    /// More tokens than any request may have.
    TooLarge { tokens: usize, limit: usize },
    /// Its deadline has passed.
    Expired,
    /// As many requests as the queue holds are waiting.
    QueueFull { limit: usize },
    /// The tokens waiting, with its own, would be more than the limit.
    TooManyTokens { queued: usize, limit: usize },
}

impl Refusal {
    /// The HTTP status that answers it: 400 for `Invalid`, 413 (Content
    /// Too Large) for `TooLarge`, and 503 (Service Unavailable) for the
    /// three that say the server is busy, as RFC 9110 has it.
    pub fn status(&self) -> u16 {
        todo!()
    }
}

/// The queue's limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueConfig {
    /// The most requests waiting.
    pub max_requests: usize,
    /// The most tokens waiting, by [`Request::tokens`].
    pub max_tokens: usize,
    /// The most tokens one request may have.
    pub max_request_tokens: usize,
    /// While more than this many wait, take the newest (the stretch).
    pub lifo_above: Option<usize>,
}

impl QueueConfig {
    /// No limits, first in first out.
    pub const UNBOUNDED: QueueConfig = QueueConfig {
        max_requests: usize::MAX,
        max_tokens: usize::MAX,
        max_request_tokens: usize::MAX,
        lifo_above: None,
    };
}

/// Requests waiting for the model.
#[derive(Clone, Debug)]
pub struct Queue {
    // What it holds is yours to choose: the limits, the requests waiting
    // in the order they arrived, their tokens, and the expired ones set
    // aside.
}

impl Queue {
    /// An empty queue with the limits of `config`.
    pub fn new(config: QueueConfig) -> Queue {
        todo!()
    }

    /// Its limits.
    pub fn config(&self) -> &QueueConfig {
        todo!()
    }

    /// The requests waiting (not those set aside).
    pub fn len(&self) -> usize {
        todo!()
    }

    /// Whether none is waiting.
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// The tokens of the requests waiting, by [`Request::tokens`].
    pub fn tokens(&self) -> usize {
        todo!()
    }

    /// Lets `request` in at `now`, or refuses it, by the rules above.
    pub fn push(&mut self, request: Request, now: u64) -> Result<(), Refusal> {
        todo!()
    }

    /// Sets aside every waiting request that has expired at `now`.
    pub fn expire(&mut self, now: u64) {
        todo!()
    }

    /// The request [`Queue::pop`] would take at `now`, after setting
    /// aside the expired.
    pub fn peek(&mut self, now: u64) -> Option<&Request> {
        todo!()
    }

    /// The oldest request waiting, expired or not.
    pub fn oldest(&self) -> Option<&Request> {
        todo!()
    }

    /// Takes the next request at `now`: never an expired one. The oldest,
    /// or the newest while more than `lifo_above` wait.
    pub fn pop(&mut self, now: u64) -> Option<Request> {
        todo!()
    }

    /// The requests set aside as expired since the last call, in the order
    /// they arrived.
    pub fn take_expired(&mut self) -> Vec<Request> {
        todo!()
    }
}
