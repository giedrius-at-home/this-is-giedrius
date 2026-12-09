//! Milestone 7: the scaling study's arithmetic.
//!
//! The program (`src/main.rs`) times the solvers; this module turns the
//! times into the table of the lesson *Strong and weak scaling, measured
//! honestly*, and the table into CSV. The tests give it times and check
//! the arithmetic: no test here looks at a clock's value.
//!
//! **Strong scaling**: the same plate on p workers. Against the serial
//! solver's time T(1) on the same plate:
//!
//! - speed-up S = T(1) ÷ T(p), and efficiency E = S ÷ p;
//! - the Karp-Flatt serial fraction e = (1/S − 1/p) ÷ (1 − 1/p), the
//!   share of T(1) that each row implies did not get faster, defined for
//!   p > 1 only.
//!
//! **Weak scaling**: the plate grown with p, the rows a worker owns the
//! same. Against the serial solver's time T(1) on the plate of one
//! worker: the weak efficiency E = T(1) ÷ T(p), whose ideal is 1, and
//! the scaled speed-up S = p × E. No Karp-Flatt.
//!
//! Every time is the **minimum** of the repetitions: what disturbs a run
//! only makes it longer. The median and the maximum go into the table
//! too, so that a reader sees the spread.

use std::fmt::Write;
use std::time::Instant;

/// The smallest of `times`.
///
/// # Panics
///
/// When `times` is empty, with a message that contains `no times`.
pub fn min(times: &[f64]) -> f64 {
    todo!()
}

/// The median of `times`: the middle one of an odd number, sorted, and
/// the mean of the two middle ones of an even number.
///
/// # Panics
///
/// When `times` is empty, with a message that contains `no times`.
pub fn median(times: &[f64]) -> f64 {
    todo!()
}

/// The speed-up of a run of `tp` seconds over a baseline of `t1`.
pub fn speedup(t1: f64, tp: f64) -> f64 {
    todo!()
}

/// The efficiency of a run of `tp` seconds on `p` workers against `t1`.
pub fn efficiency(t1: f64, tp: f64, p: usize) -> f64 {
    todo!()
}

/// The Karp-Flatt serial fraction of a run of `tp` seconds on `p`
/// workers against `t1`; `None` for `p` of 0 or 1.
pub fn karp_flatt(t1: f64, tp: f64, p: usize) -> Option<f64> {
    todo!()
}

/// Calls `run` exactly `reps` times, and answers how long each call took,
/// in seconds, in order.
///
/// # Panics
///
/// When `reps` is 0, with a message that contains `at least one`.
pub fn time_reps(reps: usize, mut run: impl FnMut()) -> Vec<f64> {
    todo!()
}

/// Which study a row belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scaling {
    Strong,
    Weak,
}

impl Scaling {
    /// `strong` or `weak`, as the CSV writes it.
    pub fn name(self) -> &'static str {
        todo!()
    }
}

/// The times of one solver on one plate with one number of workers.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// The solver: `serial`, `threads`, `ranks` or `tcp`.
    pub mode: String,
    /// The workers: threads or ranks; 1 for the serial solver.
    pub p: usize,
    /// The plate's rows and columns, edges included.
    pub rows: usize,
    pub cols: usize,
    /// The steps each run took.
    pub steps: usize,
    /// The seconds of each repetition.
    pub times: Vec<f64>,
}

/// One row of the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub scaling: Scaling,
    pub mode: String,
    pub p: usize,
    pub rows: usize,
    pub cols: usize,
    pub steps: usize,
    pub reps: usize,
    /// The minimum, the median and the maximum of the times, in seconds.
    pub min: f64,
    pub median: f64,
    pub max: f64,
    /// Strong: S = T(1) ÷ T(p). Weak: the scaled speed-up p × E.
    pub speedup: f64,
    /// Strong: S ÷ p. Weak: T(1) ÷ T(p).
    pub efficiency: f64,
    /// Strong with p > 1 only.
    pub karp_flatt: Option<f64>,
}

impl Row {
    /// The row of `sample` in a study of `scaling`, against a baseline
    /// of `t1` seconds (the serial solver's minimum, on the same plate
    /// for strong scaling and on the plate of one worker for weak), as
    /// the module says.
    ///
    /// # Panics
    ///
    /// When the sample has no times, as [`min`].
    pub fn new(scaling: Scaling, t1: f64, sample: &Sample) -> Row {
        todo!()
    }
}

/// The header line of the CSV, without its newline.
pub const CSV_HEADER: &str =
    "scaling,mode,p,rows,cols,steps,reps,min_s,median_s,max_s,speedup,efficiency,karp_flatt";

/// The table as CSV: [`CSV_HEADER`] and then one line for each row, in
/// order, every line ending in `\n`. Times in seconds with 6 decimals
/// (`{:.6}`), the speed-up, the efficiency and e with 3 (`{:.3}`), and an
/// empty field where e is `None`.
pub fn csv(rows: &[Row]) -> String {
    todo!()
}
