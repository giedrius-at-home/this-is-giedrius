//! What the milestones' tests share: a time limit for code that might
//! loop for ever, inputs that are the same on every run, fresh folders,
//! and the plain product the kernels are checked against.
//!
//! Every test file uses some of this and none uses all of it.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use cuda_kernels::rng::Rng;

/// The limit for a launch that might never end (an executor that waits
/// for a barrier nobody reaches): far more than any test needs, so that a
/// test fails only when the code really loops, never because the machine
/// is busy.
pub const LIMIT: Duration = Duration::from_secs(60);

/// Runs `work` on a thread of its own and answers its result, or panics
/// with `what` when it has not finished within [`LIMIT`]. A thread that
/// has not finished is left behind; it does not keep the test program
/// from ending. A panic in `work` is a panic here, with its message.
pub fn within<R: Send + 'static>(what: &str, work: impl FnOnce() -> R + Send + 'static) -> R {
    let (done, wait) = mpsc::channel();
    let worker = thread::spawn(move || {
        // The receiver may have given up waiting; that is fine.
        let _ = done.send(work());
    });
    match wait.recv_timeout(LIMIT) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => panic!("{what} did not finish within {LIMIT:?}"),
        // The work panicked: the same panic, with its message, here.
        Err(RecvTimeoutError::Disconnected) => match worker.join() {
            Err(panic) => std::panic::resume_unwind(panic),
            Ok(()) => panic!("{what} ended without an answer"),
        },
    }
}

/// n floats in [-1, 1) from the generator.
pub fn values(seed: u64, n: usize) -> Vec<f32> {
    Rng::new(seed).signed_vec(n)
}

/// n whole numbers in -k..k as floats: their sums are exact in any order.
pub fn ints(seed: u64, n: usize, k: u64) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    (0..n).map(|_| rng.below(2 * k) as f32 - k as f32).collect()
}

/// The bits of a vector, to compare with `assert_eq!` (which tells -0.0
/// from 0.0, as bits do).
pub fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// C = A·B, row-major n × n, each element summed over k = 0..n in order
/// into an f32 from 0.0: the order every product kernel here keeps.
pub fn plain_matmul(n: usize, a: &[f32], b: &[f32]) -> Vec<f32> {
    let mut c = vec![0.0_f32; n * n];
    for row in 0..n {
        for col in 0..n {
            let mut sum = 0.0_f32;
            for k in 0..n {
                sum += a[row * n + k] * b[k * n + col];
            }
            c[row * n + col] = sum;
        }
    }
    c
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
