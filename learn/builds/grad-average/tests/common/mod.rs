//! What the milestones' tests share: a time limit for code that might
//! hang, ranks run on threads, fresh folders, and vectors that look
//! random and are the same on every run.
//!
//! Every test file uses some of this and none uses all of it.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use grad_average::rng::Rng;
use grad_average::{Counters, Transport};

/// The limit for code that must finish: far more than it needs, so that a
/// test fails only when the code really waits for ever (a rank that waits
/// for a message nobody sends), never because the machine is busy.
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

/// Runs `work` once a transport, each on its own thread, and answers the
/// results in rank order. Panics if a rank panics.
pub fn on_ranks<T, R>(transports: Vec<T>, work: impl Fn(T) -> R + Send + Sync + 'static) -> Vec<R>
where
    T: Transport + 'static,
    R: Send + 'static,
{
    let work = std::sync::Arc::new(work);
    let handles: Vec<_> = transports
        .into_iter()
        .map(|t| {
            let work = work.clone();
            thread::spawn(move || work(t))
        })
        .collect();
    handles
        .into_iter()
        .map(|h| h.join().expect("a rank panicked"))
        .collect()
}

/// Rank r's vector of n values for a test: signs and sizes mixed over ten
/// powers of two either way, so that the order of an addition shows in
/// the last bits.
pub fn values(seed: u64, r: usize, n: usize) -> Vec<f32> {
    let mut rng = Rng::new(seed.wrapping_mul(1000).wrapping_add(r as u64));
    (0..n)
        .map(|_| {
            let size = 2f32.powi(rng.below(21) as i32 - 10);
            (rng.unit() * 2.0 - 1.0) * size
        })
        .collect()
}

/// A folder of its own for a test, empty, under Cargo's folder for test
/// files (inside `target`).
pub fn fresh_dir(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a test folder");
    dir
}

/// The bits of a vector, to compare with `assert_eq!` (which tells -0.0
/// from 0.0, and a NaN from itself, as bits do).
pub fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// The sent messages and bytes of every rank.
pub fn sent(counters: &[Counters]) -> Vec<(u64, u64)> {
    counters
        .iter()
        .map(|c| (c.sent_messages, c.sent_bytes))
        .collect()
}
