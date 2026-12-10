//! What the milestones' tests share: requests made in one line, numbers
//! that look random and are the same on every run, solo runs to compare
//! with, and a time limit for code that might hang.
//!
//! Every test file uses some of this and none uses all of it.
#![allow(dead_code)]

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use batch_server::model::{MAX_CONTEXT, Macs, Model, SplitMix64, Token, VOCAB};
use batch_server::{QueueConfig, Request};

/// The limit for code that must finish: far more than it needs, so that a
/// test fails only when the code really waits for ever, never because the
/// machine is busy.
pub const LIMIT: Duration = Duration::from_secs(30);

/// Runs `work` on a thread of its own and answers its result, or panics
/// with `what` when it has not finished within [`LIMIT`]. A thread that has
/// not finished is left behind; it does not keep the test program from
/// ending.
pub fn within<R: Send + 'static>(what: &str, work: impl FnOnce() -> R + Send + 'static) -> R {
    let (done, wait) = mpsc::channel();
    thread::spawn(move || {
        // The receiver may have given up waiting; that is fine.
        let _ = done.send(work());
    });
    match wait.recv_timeout(LIMIT) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => panic!("{what} did not finish within {LIMIT:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("{what} panicked"),
    }
}

/// A request with no deadline.
pub fn req(id: u64, prompt: &[Token], max_new: usize, arrival: u64) -> Request {
    Request {
        id,
        prompt: prompt.to_vec(),
        max_new,
        arrival,
        deadline: None,
    }
}

/// The same with a deadline.
pub fn due(id: u64, prompt: &[Token], max_new: usize, arrival: u64, deadline: u64) -> Request {
    Request {
        deadline: Some(deadline),
        ..req(id, prompt, max_new, arrival)
    }
}

/// A prompt of `len` tokens that looks random.
pub fn prompt(rng: &mut SplitMix64, len: usize) -> Vec<Token> {
    (0..len)
        .map(|_| rng.range(0, VOCAB as u64 - 1) as Token)
        .collect()
}

/// The tokens the model gives `prompt` alone, without a cache: what every
/// other way of generating must give.
pub fn solo(model: &Model, prompt: &[Token], new: usize) -> Vec<Token> {
    assert!(prompt.len() + new <= MAX_CONTEXT);
    model.generate_uncached(prompt, new, &mut Macs::default())
}

/// A queue's limits with only the number of requests bounded.
pub fn holding(max_requests: usize) -> QueueConfig {
    QueueConfig {
        max_requests,
        ..QueueConfig::UNBOUNDED
    }
}
