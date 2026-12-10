//! Experiment 9: a plain sum against Kahan's, in `f32`.
//!
//! ```text
//! cargo run --release --bin e9_precision
//! ```
//!
//! One number added to a total again and again: 1.0 twenty million
//! times, then 0.1 ten million times. Each is done three ways: a plain
//! loop in `f32`, Kahan's compensated loop in `f32`, and a plain loop in
//! `f64` for comparison.
//!
//! Lesson: floating-point error and when it grows.

use std::hint::black_box;

use perf_lab::time;

/// `x` added `n` times, in order.
#[inline(never)]
fn plain(x: f32, n: u32) -> f32 {
    let mut sum = 0.0f32;
    for _ in 0..n {
        sum += x;
    }
    sum
}

/// The same with Kahan's compensation: `c` carries what the last
/// addition lost, and the next term gives it back.
#[inline(never)]
fn kahan(x: f32, n: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut c = 0.0f32; // the error carried so far
    for _ in 0..n {
        let y = x - c; // the term, corrected
        let t = sum + y; // rounds: the low bits of y fall off
        c = (t - sum) - y; // what went in, less what should have
        sum = t;
    }
    sum
}

/// The plain loop with a total of 53 significant bits in place of 24.
#[inline(never)]
fn wide(x: f32, n: u32) -> f64 {
    let mut sum = 0.0f64;
    for _ in 0..n {
        sum += f64::from(x);
    }
    sum
}

fn main() {
    for (x, n) in [(1.0f32, 20_000_000u32), (0.1, 10_000_000)] {
        // `black_box` keeps the compiler from working with the constants.
        let (x, n) = (black_box(x), black_box(n));
        let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
        let plain_s = time(|| a = plain(x, n));
        let kahan_s = time(|| b = kahan(x, n));
        let wide_s = time(|| c = wide(x, n));
        let ns = |seconds: f64| seconds * 1e9 / f64::from(n);
        println!("{x:?} added {n} times:");
        println!("  plain f32  {a:>18.3}   {:5.2} ns an add", ns(plain_s));
        println!("  Kahan f32  {b:>18.3}   {:5.2} ns an add", ns(kahan_s));
        println!("  plain f64  {c:>18.3}   {:5.2} ns an add", ns(wide_s));
    }
}
