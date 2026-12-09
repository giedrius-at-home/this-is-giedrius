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
    assert!(!times.is_empty(), "no times to take the minimum of");
    times.iter().copied().fold(f64::INFINITY, f64::min)
}

/// The median of `times`: the middle one of an odd number, sorted, and
/// the mean of the two middle ones of an even number.
///
/// # Panics
///
/// When `times` is empty, with a message that contains `no times`.
pub fn median(times: &[f64]) -> f64 {
    assert!(!times.is_empty(), "no times to take the median of");
    let mut sorted = times.to_vec();
    sorted.sort_by(f64::total_cmp);
    let half = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[half]
    } else {
        (sorted[half - 1] + sorted[half]) / 2.0
    }
}

/// The speed-up of a run of `tp` seconds over a baseline of `t1`.
pub fn speedup(t1: f64, tp: f64) -> f64 {
    t1 / tp
}

/// The efficiency of a run of `tp` seconds on `p` workers against `t1`.
pub fn efficiency(t1: f64, tp: f64, p: usize) -> f64 {
    speedup(t1, tp) / p as f64
}

/// The Karp-Flatt serial fraction of a run of `tp` seconds on `p`
/// workers against `t1`; `None` for `p` of 0 or 1.
pub fn karp_flatt(t1: f64, tp: f64, p: usize) -> Option<f64> {
    if p < 2 {
        return None;
    }
    let p = p as f64;
    Some((1.0 / speedup(t1, tp) - 1.0 / p) / (1.0 - 1.0 / p))
}

/// Calls `run` exactly `reps` times, and answers how long each call took,
/// in seconds, in order.
///
/// # Panics
///
/// When `reps` is 0, with a message that contains `at least one`.
pub fn time_reps(reps: usize, mut run: impl FnMut()) -> Vec<f64> {
    assert!(reps > 0, "it takes at least one repetition");
    (0..reps)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64()
        })
        .collect()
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
        match self {
            Scaling::Strong => "strong",
            Scaling::Weak => "weak",
        }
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
        let tp = min(&sample.times);
        let (speedup, efficiency, karp) = match scaling {
            Scaling::Strong => (
                speedup(t1, tp),
                efficiency(t1, tp, sample.p),
                karp_flatt(t1, tp, sample.p),
            ),
            Scaling::Weak => {
                let e = t1 / tp;
                (sample.p as f64 * e, e, None)
            }
        };
        Row {
            scaling,
            mode: sample.mode.clone(),
            p: sample.p,
            rows: sample.rows,
            cols: sample.cols,
            steps: sample.steps,
            reps: sample.times.len(),
            min: tp,
            median: median(&sample.times),
            max: sample
                .times
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max),
            speedup,
            efficiency,
            karp_flatt: karp,
        }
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
    let mut out = String::from(CSV_HEADER);
    out.push('\n');
    for r in rows {
        let karp = r.karp_flatt.map(|e| format!("{e:.3}")).unwrap_or_default();
        writeln!(
            out,
            "{},{},{},{},{},{},{},{:.6},{:.6},{:.6},{:.3},{:.3},{}",
            r.scaling.name(),
            r.mode,
            r.p,
            r.rows,
            r.cols,
            r.steps,
            r.reps,
            r.min,
            r.median,
            r.max,
            r.speedup,
            r.efficiency,
            karp
        )
        .expect("writing to a String");
    }
    out
}
