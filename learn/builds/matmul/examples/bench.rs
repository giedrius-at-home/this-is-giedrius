//! The study: GFLOP/s for the versions of the product, at the sizes and
//! thread counts you ask for. Run it with
//!
//! ```text
//! cargo run --release --example bench
//! cargo run --release --example bench -- 512 naive ikj
//! cargo run --release --example bench -- 1024 --peak 51.2
//! cargo run --release --example bench -- 512 1024 2048 threads --threads 8
//! ```
//!
//! A number is a size n of the two n × n matrices (256 and 512 when
//! none is given). A name is a version to measure: `naive`, `ikj`,
//! `blocked`, `packed`, `simd`, `threads` (all six when none is given).
//! `--threads` sets the most threads tried (all the cores when it is not
//! given), `--runs` how many times a product is run for its best time,
//! and `--peak` is the peak of one core in GFLOP/s as you worked it
//! out, against which the best version on one thread is then set.
//!
//! Without `--release` the figures mean nothing.
//!
//! All the measuring is done by `matmul::study`, which is yours to
//! write. The lines need its harness (milestone 2), so from then on you
//! can measure every version you have written by naming it. A version
//! you have not written yet stops the bench at its `todo!`, and so does
//! the scaling table under the `threads` lines until milestone 7.

use std::process::ExitCode;
use std::thread;

use matmul::study::{Row, Version, measure, scaling};
use matmul::{Blocking, Kernel, TILE};

const USAGE: &str = "usage: bench [N ...] [VERSION ...] [--threads T] [--runs R] [--peak GFLOPS]
  N          a size of the n × n matrices (256 512)
  VERSION    naive, ikj, blocked, packed, simd or threads (all of them)
  --threads  the most threads to try (all the cores)
  --runs     how many times each product is run for its best time (3)
  --peak     the peak of one core in GFLOP/s, to set the result against";

/// A product that takes longer than this many seconds is run once.
const LONG: f64 = 0.5;

struct Options {
    sizes: Vec<usize>,
    versions: Vec<Version>,
    threads: usize,
    runs: usize,
    peak: Option<f64>,
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        sizes: Vec::new(),
        versions: Vec::new(),
        threads: thread::available_parallelism().map_or(1, usize::from),
        runs: 3,
        peak: None,
    };
    while let Some(arg) = args.next() {
        let mut value = |what: &str| {
            args.next()
                .ok_or_else(|| format!("{arg} needs {what} after it"))
        };
        match arg.as_str() {
            "--threads" => options.threads = positive(&value("a number of threads")?)?,
            "--runs" => options.runs = positive(&value("a number of runs")?)?,
            "--peak" => {
                let peak = value("a rate in GFLOP/s")?;
                let peak = peak
                    .parse::<f64>()
                    .ok()
                    .filter(|peak| peak.is_finite() && *peak > 0.0)
                    .ok_or_else(|| format!("{peak} is not a rate in GFLOP/s"))?;
                options.peak = Some(peak);
            }
            flag if flag.starts_with('-') => return Err(format!("there is no option {flag}")),
            size if size.starts_with(|first: char| first.is_ascii_digit()) => {
                options.sizes.push(positive(size)?);
            }
            name => {
                let version = Version::from_name(name)
                    .ok_or_else(|| format!("there is no version named {name}"))?;
                options.versions.push(version);
            }
        }
    }
    if options.sizes.is_empty() {
        options.sizes = vec![256, 512];
    }
    if options.versions.is_empty() {
        options.versions = Version::ALL.to_vec();
    }
    Ok(options)
}

fn positive(text: &str) -> Result<usize, String> {
    text.parse::<usize>()
        .ok()
        .filter(|number| *number > 0)
        .ok_or_else(|| format!("{text} is not a whole number above zero"))
}

/// The best of `runs` products. The first one is timed alone: it warms
/// the caches up, and a product that turns out to be long is not run
/// again.
fn timed(version: Version, n: usize, threads: usize, runs: usize) -> Row {
    let first = measure(version, n, threads, 1);
    if runs == 1 || first.seconds > LONG {
        return first;
    }
    let rest = measure(version, n, threads, runs - 1);
    if rest.seconds < first.seconds {
        rest
    } else {
        first
    }
}

/// 1, 2, 4 and so on up to `most`, and `most` itself.
fn thread_counts(most: usize) -> Vec<usize> {
    let mut counts: Vec<usize> = (0..)
        .map(|power| 1 << power)
        .take_while(|count| *count < most)
        .collect();
    counts.push(most);
    counts
}

/// What the versions asked for are built from, where they use it.
fn settings(options: &Options) {
    let uses = |versions: &[Version]| versions.iter().any(|v| options.versions.contains(v));
    if uses(&[Version::Blocked]) {
        println!("blocked: tiles of {TILE}");
    }
    if uses(&[Version::Packed, Version::Simd, Version::Threads]) {
        let blocking = Blocking::default();
        println!(
            "packed, simd, threads: blocks of {} rows × {} deep × {} columns",
            blocking.rows, blocking.depth, blocking.cols
        );
    }
    if uses(&[Version::Simd, Version::Threads]) {
        println!("simd, threads: the {} kernel", Kernel::detect().name());
    }
}

fn study(options: &Options, n: usize) {
    // The versions that run on one thread.
    let mut best: Option<Row> = None;
    for version in &options.versions {
        if *version == Version::Threads {
            continue;
        }
        let row = timed(*version, n, 1, options.runs);
        println!("{row}");
        if best.is_none_or(|best| row.gflops > best.gflops) {
            best = Some(row);
        }
    }

    // The last version, on more and more threads.
    if options.versions.contains(&Version::Threads) {
        let rows: Vec<Row> = thread_counts(options.threads)
            .into_iter()
            .map(|threads| {
                let row = timed(Version::Threads, n, threads, options.runs);
                println!("{row}");
                row
            })
            .collect();
        println!();
        println!("threads        time    speed-up  efficiency  serial fraction");
        for line in scaling(&rows) {
            println!("{line}");
        }
    }

    if let (Some(peak), Some(best)) = (options.peak, best) {
        println!();
        println!(
            "on one thread, {} reaches {:.2} GFLOP/s: {:.0}% of a core's peak of {peak} GFLOP/s",
            best.version.name(),
            best.gflops,
            100.0 * best.gflops / peak
        );
    }
}

fn main() -> ExitCode {
    let options = match options(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(problem) => {
            eprintln!("{problem}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    if cfg!(debug_assertions) {
        eprintln!("this is a debug build: run it with --release, or the figures mean nothing");
    }

    println!(
        "{} cores; the best of {} runs of each product, and one run when it takes over {LONG} s",
        thread::available_parallelism().map_or(1, usize::from),
        options.runs
    );
    settings(&options);
    for n in &options.sizes {
        println!();
        study(&options, *n);
    }
    ExitCode::SUCCESS
}
