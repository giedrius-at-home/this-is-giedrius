//! What the milestones' tests share: matrices that are the same on every
//! run, the product worked out the slow and obvious way to compare with,
//! the two ways a result is compared, and a limit on how long a test may
//! take.
//!
//! Every test file uses some of this and none uses all of it. All of it
//! stands on the `Matrix` of milestone 1.
#![allow(dead_code)]

use std::panic;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use matmul::Matrix;

/// Numbers that look random and are the same on every run (xorshift64*).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // A xorshift generator must not start at zero.
        Rng(seed.max(1))
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A value of at least −1 and less than 1.
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64 * 2.0 - 1.0
    }

    /// A whole number from −8 to 8.
    pub fn small(&mut self) -> f64 {
        (self.next() >> 33) as f64 % 17.0 - 8.0
    }
}

/// A matrix of values between −1 and 1. The same seed gives the same
/// matrix.
pub fn random(rows: usize, cols: usize, seed: u64) -> Matrix {
    let mut rng = Rng::new(seed);
    Matrix::from_fn(rows, cols, |_, _| rng.unit())
}

/// A matrix of whole numbers from −8 to 8. Products and sums of these
/// are whole numbers far below 2⁵³, so every `f64` operation on them is
/// exact, in any order and fused or not: every correct version of the
/// product gives the same matrix, to the last bit.
pub fn integers(rows: usize, cols: usize, seed: u64) -> Matrix {
    let mut rng = Rng::new(seed);
    Matrix::from_fn(rows, cols, |_, _| rng.small())
}

/// The shapes the products are tried on, as (m, p, n) for an m × p
/// matrix times a p × n one: single rows and columns, sizes that are
/// and are not multiples of the micro-tile's 4 and 8, and every kind of
/// empty.
pub const SHAPES: &[(usize, usize, usize)] = &[
    (1, 1, 1),
    (1, 5, 1),
    (5, 1, 5),
    (1, 7, 3),
    (3, 7, 1),
    (2, 3, 4),
    (4, 3, 2),
    (3, 3, 3),
    (4, 8, 8),
    (5, 8, 9),
    (3, 9, 7),
    (8, 4, 16),
    (7, 7, 7),
    (9, 9, 9),
    (16, 16, 16),
    (17, 5, 13),
    (5, 33, 3),
    (12, 20, 24),
    (0, 3, 4),
    (3, 0, 4),
    (3, 4, 0),
    (0, 0, 5),
    (1, 0, 1),
    (0, 0, 0),
];

/// The product as the formula reads, one element at a time: each is the
/// sum for k = 0, 1, … in that order, starting from 0.0.
pub fn model(a: &Matrix, b: &Matrix) -> Matrix {
    assert_eq!(a.cols(), b.rows(), "the test's own shapes do not fit");
    Matrix::from_fn(a.rows(), b.cols(), |i, j| {
        let mut sum = 0.0;
        for k in 0..a.cols() {
            sum += a[(i, k)] * b[(k, j)];
        }
        sum
    })
}

/// The product as the packed versions must compute it: the inner index
/// is cut into runs of `depth`, each run is summed in order from 0.0
/// (with a fused multiply-add for every step when `fused`), and the
/// runs' sums are added in order, from 0.0.
pub fn model_runs(a: &Matrix, b: &Matrix, depth: usize, fused: bool) -> Matrix {
    assert_eq!(a.cols(), b.rows(), "the test's own shapes do not fit");
    assert!(depth > 0);
    let inner = a.cols();
    Matrix::from_fn(a.rows(), b.cols(), |i, j| {
        let mut total = 0.0;
        let mut start = 0;
        while start < inner {
            let end = start + depth.min(inner - start);
            let mut sum = 0.0;
            for k in start..end {
                sum = if fused {
                    a[(i, k)].mul_add(b[(k, j)], sum)
                } else {
                    sum + a[(i, k)] * b[(k, j)]
                };
            }
            total += sum;
            start = end;
        }
        total
    })
}

/// Fails unless `got` has the shape of `want` and every element is
/// equal to its element (or both are NaN).
#[track_caller]
pub fn assert_same(got: &Matrix, want: &Matrix, what: &str) {
    assert_eq!(got.shape(), want.shape(), "{what}: the shape of the result");
    for i in 0..want.rows() {
        for j in 0..want.cols() {
            let (g, w) = (got[(i, j)], want[(i, j)]);
            assert!(
                g == w || (g.is_nan() && w.is_nan()),
                "{what}: element ({i}, {j}) is {g:?}, and it must be exactly {w:?}"
            );
        }
    }
}

/// Fails unless `got` is the product `a · b` within the rounding any
/// order of the additions may cause.
///
/// The tolerance for element (i, j), whose sum has p terms, is
/// `2 · p · ε · (|a[i][0]·b[0][j]| + … + |a[i][p−1]·b[p−1][j]|)` with
/// ε = `f64::EPSILON` = 2⁻⁵². A sum of p products computed in floating
/// point, in any order, fused or not, lies within half of that of the
/// true sum, so two correct versions lie within it of each other.
#[track_caller]
pub fn assert_close(got: &Matrix, a: &Matrix, b: &Matrix, what: &str) {
    let want = model(a, b);
    assert_eq!(got.shape(), want.shape(), "{what}: the shape of the result");
    let terms = a.cols();
    for i in 0..want.rows() {
        for j in 0..want.cols() {
            let size: f64 = (0..terms).map(|k| (a[(i, k)] * b[(k, j)]).abs()).sum();
            let tolerance = 2.0 * terms as f64 * f64::EPSILON * size;
            let (g, w) = (got[(i, j)], want[(i, j)]);
            assert!(
                (g - w).abs() <= tolerance,
                "{what}: element ({i}, {j}) is {g:?}, and the formula gives {w:?}: \
                 that is further apart than the {tolerance:e} that rounding allows"
            );
        }
    }
}

/// Run `body` on a thread of its own and answer what it returns, or fail
/// the test if it has not finished after `seconds`.
///
/// Code with threads that is wrong often does not fail: it waits for
/// ever. This turns "the test hangs" into "the test fails and says
/// where". (The thread that hangs stays behind until the test program
/// exits.)
pub fn within<T: Send + 'static>(
    seconds: u64,
    what: &str,
    body: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (done, result) = mpsc::channel();
    let runner = thread::spawn(move || {
        // If `body` panics, `done` is dropped unsent.
        let _ = done.send(body());
    });
    match result.recv_timeout(Duration::from_secs(seconds)) {
        Ok(value) => {
            runner.join().expect("the body has returned");
            value
        }
        Err(RecvTimeoutError::Timeout) => panic!(
            "{what} had not finished after {seconds} s: a thread that waits for ever, or a loop that cannot end"
        ),
        Err(RecvTimeoutError::Disconnected) => match runner.join() {
            // The body failed an assertion: fail the test with it.
            Err(payload) => panic::resume_unwind(payload),
            Ok(()) => unreachable!("the body returned and sent nothing"),
        },
    }
}
