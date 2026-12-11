//! Lesson 8: strong and weak scaling, measured honestly.
//!
//! Its figures: three measured tables to fit Amdahl's law to from two
//! points and to judge by the Karp-Flatt metric; a model of a strong-scaling
//! curve with four causes that bend it and a cache that can lift it; the
//! same model grown with the cores, weak against strong; and the bill and
//! the time to solution of a job against the cores, with a queue.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![scaling()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "scal-fit" => Box::new(Fit::new(spec)),
        "scal-causes" => Box::new(Causes::new(spec)),
        "scal-weak" => Box::new(Weak::new(spec)),
        "scal-bill" => Box::new(Bill::new(spec)),
        _ => return None,
    })
}

/// The program of the lesson, `scal.rs`, built with rustc 1.99.1 `-O` and
/// run on the server (2 Neoverse-N1 cores, shared with other sessions).
const RUN: &str = "load average before: 1.76 1.83 1.82 1/415 1288986
plate 48 x 48 (36 KiB in two grids), 2000 sweeps, 5 runs after 1 warm-up:
  serial    min      3.8 ms  median      3.9 ms  max     11.3 ms  sum 57285.775598
  1 thread  min    194.0 ms  median    211.1 ms  max    255.1 ms  sum 57285.775598
  2 threads min    270.2 ms  median    316.3 ms  max    461.0 ms  sum 57285.775598
plate 320 x 320 (1600 KiB in two grids), 1000 sweeps, 5 runs after 1 warm-up:
  serial    min     85.8 ms  median     87.4 ms  max     95.9 ms  sum 553577.079691
  1 thread  min    196.2 ms  median    248.2 ms  max    252.6 ms  sum 553577.079691
  2 threads min    271.7 ms  median    375.5 ms  max    393.7 ms  sum 553577.079691
plate 2048 x 2048 (65536 KiB in two grids), 25 sweeps, 5 runs after 1 warm-up:
  serial    min    103.2 ms  median    104.1 ms  max    119.5 ms  sum 687722.713896
  1 thread  min    106.7 ms  median    108.7 ms  max    111.8 ms  sum 687722.713896
  2 threads min    111.5 ms  median    117.2 ms  max    124.9 ms  sum 687722.713896
load average after: 2.02 1.89 1.84 2/433 1343521";

/// The timing harness of that program; `sweep` is the one of
/// `parallel.loops`, with the side passed in.
const PROGRAM: &str = r#"fn serial(old: &[f64], new: &mut [f64], n: usize) {
    for i in 1..n - 1 {
        for j in 1..n - 1 {
            new[i * n + j] = 0.25
                * (old[(i - 1) * n + j] + old[(i + 1) * n + j] + old[i * n + j - 1]
                    + old[i * n + j + 1]);
        }
    }
}

// fn sweep(old, new, n, threads): as in parallel.loops, with N passed as n.

fn plate(n: usize) -> Vec<f64> {
    let mut g = vec![0.0; n * n];
    g[..n].fill(100.0); // the top edge is hot
    g
}

/// Seconds for `sweeps` sweeps; 0 threads means the serial loop.
fn run(n: usize, sweeps: usize, threads: usize) -> (f64, f64) {
    let (mut a, mut b) = (plate(n), plate(n));
    let start = Instant::now();
    for _ in 0..sweeps {
        if threads == 0 {
            serial(&a, &mut b, n);
        } else {
            sweep(&a, &mut b, n, threads);
        }
        std::mem::swap(&mut a, &mut b);
    }
    let t = start.elapsed().as_secs_f64();
    (t, black_box(a.iter().sum()))
}

fn main() {
    let load = || std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    print!("load average before: {}", load());
    for (n, sweeps) in [(48, 2000), (320, 1000), (2048, 25)] {
        let kib = 2 * n * n * 8 / 1024;
        println!("plate {n} x {n} ({kib} KiB in two grids), {sweeps} sweeps, 5 runs after 1 warm-up:");
        for (name, threads) in [("serial  ", 0), ("1 thread", 1), ("2 threads", 2)] {
            run(n, sweeps, threads);
            let mut times = Vec::new();
            let mut sum = 0.0;
            for _ in 0..5 {
                let (t, s) = run(n, sweeps, threads);
                times.push(t * 1e3);
                sum = s;
            }
            times.sort_by(f64::total_cmp);
            println!(
                "  {name:9} min {:8.1} ms  median {:8.1} ms  max {:8.1} ms  sum {sum:.6}",
                times[0], times[2], times[4]
            );
        }
    }
    print!("load average after: {}", load());
}"#;

/// The minima of the run, in ms: for each plate, serial, 1 thread and 2
/// threads; and the sweeps of each plate.
const MINS: [[f64; 3]; 3] = [
    [3.8, 194.0, 270.2],
    [85.8, 196.2, 271.7],
    [103.2, 106.7, 111.5],
];
const SWEEPS: [f64; 3] = [2000.0, 1000.0, 25.0];

/// The stated table of the question on e: cores and seconds.
const Q_TABLE: [(f64, f64); 4] = [(1.0, 120.0), (4.0, 30.1), (16.0, 8.10), (64.0, 4.40)];
/// The weak-scaling question: cores and seconds.
const Q_WEAK: [(f64, f64); 4] = [(1.0, 42.0), (8.0, 43.1), (64.0, 45.5), (512.0, 50.4)];
/// The points the f question fits set A through (indices into `PS`).
const Q_FIT: (usize, usize) = (2, 5);

/// LUMI-C, from its page in the LUMI documentation (read 9 December 2026).
const LUMI_NODES: u64 = 2048;
const LUMI_CORES: u64 = 128;
const LUMI_SOCKET_GBS: f64 = 204.8;
/// JUPITER's Booster, from Jülich's page (last updated 26 June 2026).
const JUPITER_NODES: u64 = 5884;
const JUPITER_CORES: u64 = 288;

/// The Karp-Flatt metric of a run of `t` seconds on `p` cores, against
/// `t1` on one.
pub fn karp(t1: f64, t: f64, p: f64) -> f64 {
    let s = t1 / t;
    (1.0 / s - 1.0 / p) / (1.0 - 1.0 / p)
}

/// Amdahl's law fitted through two points: T(p) = a + b/p, and f = a/(a + b).
pub fn fit_two((pa, ta): (f64, f64), (pb, tb): (f64, f64)) -> Option<(f64, f64, f64)> {
    if (pa - pb).abs() < 1e-9 {
        return None;
    }
    let b = (ta - tb) / (1.0 / pa - 1.0 / pb);
    let a = ta - b / pa;
    Some((a / (a + b), a, b))
}

#[allow(clippy::too_many_lines)]
fn scaling() -> Lesson {
    let lumi = LUMI_NODES * LUMI_CORES;
    let jupiter = JUPITER_NODES * JUPITER_CORES;
    let cells = LUMI_SOCKET_GBS / 24.0;
    let qt = Q_TABLE;
    let q_s: Vec<f64> = qt.iter().map(|(_, t)| qt[0].1 / t).collect();
    let q_e: Vec<f64> = qt.iter().zip(&q_s).map(|((p, _), s)| s / p).collect();
    let q_k: Vec<f64> = qt
        .iter()
        .skip(1)
        .map(|(p, t)| karp(qt[0].1, *t, *p))
        .collect();
    let (fa, fb) = Q_FIT;
    let (fit_f, fit_a, fit_b) = fit_two(
        (f64::from(PS[fa]), measured(0, fa)),
        (f64::from(PS[fb]), measured(0, fb)),
    )
    .unwrap_or((0.0, 0.0, 0.0));
    let fit_64 = fit_a + fit_b / 64.0;
    let fit_miss = (fit_64 - measured(0, 6)) / measured(0, 6);
    let t1a = measured(0, 0);
    let e2_shift = karp(t1a, measured(0, 1) * 1.01, 2.0) - karp(t1a, measured(0, 1), 2.0);
    let e64_shift = karp(t1a, measured(0, 6) * 1.01, 64.0) - karp(t1a, measured(0, 6), 64.0);
    let near_miss = worst_miss(0, 0, 1);
    let far_worst = (0..PS.len())
        .flat_map(|i| (0..PS.len()).map(move |j| (i, j)))
        .filter(|(i, j)| PS[*j] >= 8 * PS[*i])
        .map(|(i, j)| worst_miss(0, i, j))
        .fold(0.0_f64, f64::max);
    let sup = |m: Model| (m.speedup(4.0), m.speedup(64.0));
    let base = Model {
        f: 0.0,
        ceiling: None,
        comm: 0.0,
        turbo: 0.1,
        cache: Some(4.0),
    };
    let (sf4, sf64) = sup(Model { f: 0.03, ..base });
    let (sc4, sc64) = sup(Model { comm: 1.0, ..base });
    let (s0_4, _) = sup(base);
    let weak_e = Q_WEAK[0].1 / Q_WEAK[3].1;
    let weak_mid = Q_WEAK[0].1 / Q_WEAK[2].1;
    let bill = Bill::new(&fig("scal-bill"));
    let b64 = bill.bill(64);
    let b128 = bill.bill(128);
    let largest = bill.largest_within();
    let least = bill.least(true);
    let least_free = bill.least(false);
    Lesson::new("parallel", "scaling", "Strong and weak scaling, measured honestly", 25)
    .summary("Design a scaling experiment that a reviewer believes, from the baseline and the pinning to the repetitions, fit and read the curve it gives, name what bends it, and choose the core count that a deadline, a budget or a queue calls for.")
    .text(&format!(
        r#"
*Amdahl, Gustafson and the algebra of scaling* gave you the formulas: Amdahl's speed-up, Gustafson's scaled speed-up, the Karp-Flatt serial fraction, the bill in core-hours. This lesson does not derive them again. It is about the experiment that produces the numbers you put into them, and the write-up that makes someone else believe the numbers.

There are two experiments, and they answer two different questions.

- **Strong scaling**: the same problem on more cores. Report the speed-up S(p) = T(1) ÷ T(p) and the efficiency E = S ÷ p. The question is *how much sooner*.
- **Weak scaling**: the problem grown with the cores, so that the work a core stays the same. Report the time against p, whose ideal is flat, and the weak efficiency T(1) ÷ T(p). The question is *how much bigger, in the same time*.

A user of a cluster usually has one of the two in mind without saying so. A fixed simulation needed by Friday is a strong question. A finer grid or a longer simulated period for next year's paper is a weak one. A request for machine time should show both, because each one hides what the other shows: a code can weak-scale to the whole machine and still be useless for getting one answer sooner, and a code that strong-scales well on a small problem may never be given a large one.

Allocations ask for evidence of scaling. The EuroHPC Joint Undertaking runs a Benchmark Access call that, in its own words, "is designed for code scalability tests or for test of AI applications", "the outcome of which is to be included in the proposal in a future EuroHPC Extreme Scale and Regular Access call" (its page, published 1 December 2025). The machines are large: LUMI's CPU partition, LUMI-C, has {} nodes of {} cores, {} cores in all (the LUMI documentation, read 9 December 2026). Nobody gives you a share of that on a promise.
"#,
        grouped(u128::from(LUMI_NODES)),
        LUMI_CORES,
        grouped(u128::from(lumi)),
    ))
    .choice(
        "which",
        "A group in Delft runs a flood model of the Rhine delta on a 200 m grid; one simulated week takes 30 hours on one node. Next year they want a 50 m grid, sixteen times the cells, and they would like the week to keep taking about 30 hours. Which experiment tells them how many nodes to ask for?",
        &[
            "A strong-scaling study of the 200 m grid on 1 to 16 nodes",
            "A weak-scaling study: 1 node with the 200 m grid's cells, then 2, 4, 8 and 16 nodes with the cells grown in proportion",
            "A single run of the 50 m grid on 16 nodes, compared with the 200 m grid on 1",
            "Either scaling study: they measure the same thing on different axes",
        ],
        1,
        "They want sixteen times the work in the same time, which is the weak question: does the time stay flat when the cells a core stay the same? The weak study answers it point by point, and shows *where* it stops being flat, which a single run cannot.

A strong study of the 200 m grid answers another question: how much sooner the small problem ends. It would make sixteen nodes look worse than they will be on the big grid, because a fixed problem cut sixteen ways has more surface for every cell of volume (*Domain decomposition and halo exchange*). The single run gives one number and no shape: if it took 50 hours, you would not know which node count bent it.

One honest caveat for this case: a grid four times finer usually needs a shorter time step too, so a simulated week takes more steps. The weak study keeps the work a core per step fixed; the steps come on top, and the request must count them.",
    )
    .text(&format!(
        r#"
**Designing the experiment.** Every choice below is something a reviewer will ask about, so decide it before the first run and write it down.

- **The baseline.** T(1) is the time of the *best serial program* you have: a plain loop with no threads, no locks, no atomics. The parallel program run on one thread is a different number, usually a larger one, and dividing by it flatters every speed-up. Sometimes the serial program does not exist or the problem does not fit one core's memory; then the baseline is the smallest run that fits (one node, say), the speed-up is relative to it, and you say so.
- **The sizes.** For strong scaling the problem must fit the memory of the smallest run, and still give each core enough work at the largest. For weak scaling, choose the work a core and grow the problem with p; check that every size fits.
- **The core counts.** Powers of two up to a full node, then whole nodes. Inside a node, the cores share the memory channels and caches; between nodes they share nothing but the network. Mixing the two in one curve without saying where the node boundary is hides the most important bend.
- **What "a node" is.** A LUMI-C node has two 64-core AMD EPYC 7763 processors, 2-way SMT for 256 hardware threads, and eight memory channels a socket rated at {} GB/s (the same page). A JUPITER Booster node at Jülich has four NVIDIA GH200 superchips, with 72 Arm cores in each Grace CPU, so {} cores beside four GPUs; the Booster has {} such nodes, {} Arm cores in all (Jülich's page, last updated 26 June 2026). For Snellius at SURF, the node types are on SURF's user wiki, which asked for a login when this lesson was written, so its numbers are left out here.
"#,
        LUMI_SOCKET_GBS,
        JUPITER_CORES,
        grouped(u128::from(JUPITER_NODES)),
        grouped(u128::from(jupiter)),
    ))
    .text(
        r#"
**Pinning.** A thread the scheduler may move is a thread whose cache, and on a two-socket node whose memory, can change under it between one sweep and the next. So every point of the curve runs with its threads or ranks bound to cores, and you check that they were.

For OpenMP, the 5.2 specification gives two environment variables (21.1.6 and 21.1.7). `OMP_PLACES` says what a place is: `threads`, `cores`, `ll_caches`, `numa_domains` or `sockets`, or an explicit list such as `"{0:4},{4:4}"`. `OMP_PROC_BIND` says how threads are put on the places: `false` lets the runtime move them, `close` assigns them to places close to the parent thread's, and `spread` makes "a sparse distribution" over the places (10.1.3). For a scaling curve inside one node:

```bash
export OMP_PLACES=cores OMP_PROC_BIND=close OMP_DISPLAY_AFFINITY=true
for p in 1 2 4 8 16 32 64 128; do OMP_NUM_THREADS=$p ./stencil; done
```

With the cores numbered socket by socket, `close` fills one socket before the next, so the curve shows where a socket's channels fill; `spread` uses both sockets from 2 threads on and shows a different curve. Pick one, and say which.

For a program that is not OpenMP, a Rust program on std threads, `taskset` from util-linux sets the CPUs a command may run on: `taskset -c 0-3 ./stencil` (2.41.3 is the version here). For MPI, Open MPI's `mpirun` binds with `--bind-to core` and prints what it did with `--display bindings`. Its 5.0.8 manual page is a lesson in itself: one paragraph says that by default "processes are bound to individual CPUs", while its quick summary says processes bind to core when there are at most 2 and to package when there are more. When the documentation disagrees with itself, do not rely on the default: say `--bind-to core` and read the bindings it prints.
"#,
    )
    .about(
        "table",
        &format!(
            "A stencil code is timed on 1, 4, 16 and 64 cores of one node: {} s, {} s, {} s and {} s. What is its Karp-Flatt serial fraction e on 64 cores, in percent?",
            tidy(qt[0].1, 2),
            tidy(qt[1].1, 2),
            tidy(qt[2].1, 2),
            tidy(qt[3].1, 2),
        ),
        (q_k[2] * 1e4).round() / 100.0,
        0.03,
        "%",
        &format!(
            "S = {} ÷ {} = {}, so E = {} and e = (1/S − 1/64) ÷ (1 − 1/64) = {}.

The whole table: speed-ups {}, {} and {}; efficiencies {}, {} and {}; e = {}, {} and {}. The efficiency falls in every row, which says only that something is lost. The trend of e says what: it *rises*, by more than a factor of ten from 4 to 64 cores, so the loss grows with the cores. That is overhead (communication, synchronisation, a shared resource filling), not a serial part, which would keep e level. Fitting Amdahl's law to this code would give a different f from every pair of rows.",
            tidy(qt[0].1, 2),
            tidy(qt[3].1, 2),
            sig(q_s[3]),
            pct(q_e[3]),
            pct(q_k[2]),
            sig(q_s[1]),
            sig(q_s[2]),
            sig(q_s[3]),
            pct(q_e[1]),
            pct(q_e[2]),
            pct(q_e[3]),
            pct(q_k[0]),
            pct(q_k[1]),
            pct(q_k[2]),
        ),
    )
    .hint("First S = T(1) ÷ T(64). Then e = (1/S − 1/p) ÷ (1 − 1/p) with p = 64.")
    .text(&format!(
        r#"
**The table, run here.** The stencil of *Data parallelism with Rayon and OpenMP*, timed three ways: `serial`, a plain double loop with no threads (the baseline); `1 thread`, that lesson's parallel `sweep`, which forks and joins its threads with `thread::scope` on every sweep, run with one thread; and `2 threads`. Three plates, chosen from this machine's caches. Its `/sys/devices/system/cpu/cpu0/cache/` lists an L1 data cache and a unified L2 but, inside this virtual machine, no sizes, and `lscpu` names the core, Neoverse-N1, but not the chip. Arm builds that core with a 64 KB L1 data cache and lets the chip maker choose 256 KB, 512 KB or 1 MB of L2 a core (Arm's Neoverse N1 platform paper); Ampere's Altra, the usual server chip of these cores, takes 1 MB, behind a system-level cache of 32 MB (16 MB on the Altra Max) shared by all cores (Ampere's Altra product brief). So the sizes below are an Altra's, assumed and not read here. Two grids of `f64`: 48 × 48 is 36 KiB, inside L1; 320 × 320 is 1 600 KiB, more than one core's L2 and less than two, though inside the shared system-level cache; 2 048 × 2 048 is 64 MiB, outside every cache. The harness times the solve alone, after one warm-up run, five times:

```rust
{PROGRAM}
```

The listing leaves out three lines that the file needs at its top, `use std::hint::black_box;`, `use std::thread;` and `use std::time::Instant;`, and the body of `sweep`, which is that lesson's with the side passed in as `n`.

Built with `rustc -O` (1.99.1), run on the server:

```
{RUN}
```

About, on two shared cores: the load average was about 1.8 before the run, other sessions' work on a machine with two cores, so the second thread rarely had a core to itself. So read this as the *form* of the table you will make, not as a result. Against the serial line, two threads ran {s48} times as fast on the small plate, {s320} on the middle one and {s2048} on the large one: slower everywhere. Two causes from this lesson are visible anyway. The fork-join: `1 thread` less `serial`, divided by the sweeps, is about {fj48} µs, {fj320} µs and {fj2048} µs a sweep, against a whole serial sweep of the small plate of {sw48} µs. And the baseline: measured against the `1 thread` line instead of the serial one, the small plate's two threads look {f48} times as fast, about fifty times better than the truth. Two shared cores cannot show a curve, and nothing here is extrapolated beyond them.
"#,
        s48 = sig(MINS[0][0] / MINS[0][2]),
        s320 = sig(MINS[1][0] / MINS[1][2]),
        s2048 = sig(MINS[2][0] / MINS[2][2]),
        fj48 = tidy((MINS[0][1] - MINS[0][0]) / SWEEPS[0] * 1000.0, 0),
        fj320 = tidy((MINS[1][1] - MINS[1][0]) / SWEEPS[1] * 1000.0, 0),
        fj2048 = tidy((MINS[2][1] - MINS[2][0]) / SWEEPS[2] * 1000.0, 0),
        sw48 = tidy(MINS[0][0] / SWEEPS[0] * 1000.0, 1),
        f48 = sig(MINS[0][1] / MINS[0][2]),
    ))
    .task(
        r#"
Fill in the table this server cannot, on your laptops. Change the program's list of thread counts to `[("serial", 0), ("1 thread", 1), ("2 threads", 2), ("4 threads", 4), ("8 threads", 8)]`, keep the plates, and on the ThinkPad or an Acer (Linux), after `lscpu -e` has told you which CPU numbers are distinct cores:

```bash
rustc -O scal.rs -o scal
taskset -c 0-7 ./scal
```

`taskset` keeps the program on those CPUs; inside them the threads may still move, which a std-thread program cannot prevent without a library. Stop the list at the number of physical cores. On the Mac there is no `taskset`: run it plugged in, and say so. For every row, write down the minimum and the median, the speed-up and efficiency against the *serial* line, and e; and the machine, the compiler and flags, and the date.
"#,
    )
    .text(&format!(
        r#"
**Reading a table with a model.** Amdahl's law has two unknowns, T(1)·f and T(1)·(1 − f), and T(p) = T(1)·f + T(1)·(1 − f)/p is a straight line in 1/p. So two measured points fix it: with a = T(1)·f and b = T(1)·(1 − f),

```
b = (T(pₐ) − T(p_b)) ÷ (1/pₐ − 1/p_b),   a = T(pₐ) − b/pₐ,   f = a ÷ (a + b)
```

Then **check a third point**. If the law fits the program, the line through two points predicts the rest within the noise of the runs. If it misses, the program is not Amdahl-shaped, and the f you computed describes nothing. The Karp-Flatt e of *Amdahl, Gustafson and the algebra of scaling* is the same test row by row: e is the f that each single row implies, measured against T(1). A level e and a fit that predicts the third point are one finding, said twice.

The noise matters most where the points are close. Near p = 2, 1/S and 1/p are nearly equal and e is their small difference: in set A of the next figure, 1% more on the 2-core time moves e by {} of a point, and 1% more on the 64-core time by {}. A fit is the same: through 1 and 2 cores, set A's line misses its other points by up to {}; through any two points eight or more times apart, it misses no point by more than {}. Fit through points far apart, and trust the rows with many cores.
"#,
        tidy(e2_shift * 100.0, 2),
        tidy(e64_shift * 100.0, 2),
        pct(near_miss),
        pct(far_worst),
    ))
    .figure(
        fig("scal-fit"),
        "Three tables, each timed on 1 to 64 cores, on log axes. The times are the model's: set A has a serial part of 4%, set B a cost that grows with every core, set C a ceiling in the memory system, each with the same small, fixed noise of up to 0.8%, so they look like measurements. Choose the two points to fit through with the sliders; the line is Amdahl's law through them. Under the plot, for every point, e and how far the fit misses it. Then give each set your verdict.",
    )
    .about(
        "fitf",
        &format!(
            "Fit Amdahl's law to set A through its 4-core and 32-core points, {} s and {} s. What f does the fit give, in percent?",
            tidy(measured(0, fa), 2),
            tidy(measured(0, fb), 2),
        ),
        (fit_f * 1e4).round() / 100.0,
        0.03,
        "%",
        &format!(
            "b = ({} − {}) ÷ (1/4 − 1/32) = {}, a = {} − {} ÷ 4 = {}, so f = {} ÷ ({} + {}) = {}.

The check: the line predicts {} s at 64 cores, and set A measured {} s, a miss of {}. That is within the noise, so the law fits, and the slightly-off {} (the model behind set A has 4%) is the noise of two points. Fit set B through the same two points and the line misses the 64-core point by a third: the f it gives is meaningless, which is what the next question is about.",
            tidy(measured(0, fa), 2),
            tidy(measured(0, fb), 2),
            sig(fit_b),
            tidy(measured(0, fa), 2),
            sig(fit_b),
            sig(fit_a),
            sig(fit_a),
            sig(fit_a),
            sig(fit_b),
            pct(fit_f),
            sig(fit_64),
            tidy(measured(0, 6), 2),
            pct(fit_miss.abs()),
            pct(fit_f),
        ),
    )
    .with(fig("scal-fit").set("a", 4).set("b", 32))
    .hint("Write T(p) = a + b/p for both points, subtract to get b, then f = a ÷ (a + b).")
    .goal(
        "judge",
        "Give each of the three sets its verdict: a serial part, an overhead that grows with the cores, or a ceiling.",
        fig("scal-fit"),
        "right=3",
        "Set A is the serial part: e stays near 4% in every row (the 2-core row reads 4.8% because of noise, as the last step warned), and a fit through any two points eight or more times apart predicts every other within about 2%.

Set B is the overhead: e falls to nearly zero at 4 cores and then climbs, 0.5%, 0.9%, 1.9%, 3.8%, and at 64 cores the time *rises* again. A fit through 4 and 16 cores misses the 64-core point by half. Something costs more with every core: communication, a lock, a reduction.

Set C is the ceiling: near-perfect to 8 cores, e at most 1.3%, and then the time stops falling at about 12.9 s and e jumps to 7%, 10%, 11.5%. Nothing serial behaves like that. Eight cores fill something shared, and for a stencil that is the memory bandwidth of *Memory bandwidth and why more cores stop helping*.",
    )
    .hint("Watch the e row as p grows: level, climbing, or near zero and then a jump?")
    .text(&format!(
        r#"
**What bends the curve, and how to tell which.** Each cause has its own signature; the point is to find it before naming it.

- **A serial part.** e is level. Confirm it in a profile of the one-core run: the share of time outside the parallel loops.
- **Memory bandwidth.** The speed-up stops at the core count where the channels are full, and e jumps there. A sweep of a plate out of cache moves about 24 bytes a cell (8 read from the old grid's next row, the other neighbours still in cache; 8 written; 8 read for the write-allocate), so one LUMI-C socket at {} GB/s can update about {} ÷ 24 ≈ {} billion cells a second, whatever its 64 cores do (half as many again with streaming stores, which skip the write-allocate read). Confirm by timing the same kernel on a plate that fits the caches: if that one scales on, the memory was the ceiling.
- **Communication.** Grows with the ranks (*Domain decomposition and halo exchange*: the surface grows as the volume a rank shrinks), so e rises steadily. Confirm by timing the exchange separately from the update.
- **Load imbalance.** The step ends when the slowest piece does. Confirm by timing each thread or rank and comparing the maximum with the mean.
- **The clock.** A processor runs one busy core faster than all of them (turbo), so the one-core baseline ran at a higher clock than the full node, and every efficiency is lower than the code deserves. Confirm with `perf stat`, which counts cycles and divides by the time; or report the frequency each run held.
- **SMT.** Two hardware threads share one core's units. `OMP_PLACES=cores` uses one a core; count cores, not threads, on the p axis, and if you use the second thread, plot it as its own point.
- **NUMA and first touch.** A grid filled by one thread lives in one NUMA domain (*Data parallelism with Rayon and OpenMP*): a socket, or, on LUMI-C, whose sockets are split into four NUMA zones each, a quarter of one. The curve then bends at that domain's boundary, not at the channels' limit. Confirm by initialising in parallel with the same division and seeing the bend move.
- **Noise.** Other jobs on the node, or the network shared with them. It does not have a shape, it has a spread: confirm with the repetitions, and with exclusive nodes (`--exclusive` in Slurm).
"#,
        LUMI_SOCKET_GBS,
        LUMI_SOCKET_GBS,
        tidy(cells, 1),
    ))
    .figure(
        fig("scal-causes"),
        "A strong-scaling curve from a model, not from a machine. One core takes 100 s; a serial share f of that runs on one core at full clock; the rest is divided among the cores, but no faster than the bandwidth ceiling allows (the cores that fill the channels); every doubling of the cores adds a communication cost; the clock falls in equal steps for every doubling of the busy cores, to the turbo drop at 128. With the plate set to fit the caches from some core count on, the pieces then run 1.5 times faster and free of the ceiling. Speed-up on log axes, the ideal dashed, the efficiency under it.",
    )
    .goal(
        "super",
        "This plate fits the caches from 4 cores on. Make the curve superlinear at 4 cores and still under 50% efficient at 64.",
        fig("scal-causes").set("cache", 4).set("f", 0).set("turbo", 10),
        "cache=4&super4=1&under64=1",
        &format!(
            "As it starts, with the turbo drop at 10% and nothing else, 4 cores give {}: the cache makes the pieces 1.5 times faster, and the clock has lost less than 3% by then. A serial share of 3% then does it: {} on 4 cores, {} on 64, {} efficient. So does a communication cost of 1 s a doubling with no serial share: {} on 4 cores, {} on 64.

The lesson is that both can be true of one honest curve. A superlinear point does not say that the code is good; it says that its pieces fit the cache. A falling efficiency does not say the code is bad; it may be the same cache effect running out. Report both, with the reason.",
            sig(s0_4),
            sig(sf4),
            sig(sf64),
            pct(sf64 / 64.0),
            sig(sc4),
            sig(sc64),
        ),
    )
    .hint("The cache gives you the superlinear point already. Which slider pulls the 64-core end down without much effect at 4?")
    .text(
        r#"
**Superlinear, honestly and not.** A speed-up above p happens for a real reason when each core's piece fits a cache that the whole problem did not: the 320 × 320 plate above was chosen to be that case, larger than one core's L2 and smaller than two. On the server it showed nothing of the kind, because about 100 µs of fork-join a sweep buried it; on your laptop, that is the row to watch. The honest report says so, and adds the run on a plate that does not fit, where the effect is gone. The dishonest cause is a slow baseline: the parallel program on one thread (the `1 thread` line of the table), a baseline built without optimisation, or a serial code nobody tuned. Hoefler and Belli's first rule of reporting (SC '15, "Scientific Benchmarking of Parallel Computing Systems") is aimed at it: "When publishing parallel speedup, report if the base case is a single parallel process or best serial execution, as well as the absolute execution performance of the base case."

**Isoefficiency**, in a paragraph. Strong scaling at a fixed size always ends: overhead grows with p while the work does not. But the overhead of p cores, T_o(p) = p·T(p) − T(1), can be held at the same share of the work by growing the work W with p. The **isoefficiency function** says how fast W must grow to hold E fixed: E stays at E₀ when W = (E₀ ÷ (1 − E₀))·T_o. For the halo of a square plate cut into blocks, every rank sends about 4N/√p cells and computes N²/p, so the total overhead grows as N·√p while the work is N²: hold their ratio and N must grow as √p, so the work N² as p. That is weak scaling with a constant work a core, which is why the stencil weak-scales. An algorithm whose overhead grows as p log p, a global sum every step on a tree, needs W to grow as p log p, faster than the machine: it scales worse, and the function tells you before you measure.
"#,
    )
    .figure(
        fig("scal-weak"),
        "The same model, grown with the cores: every core keeps 100 s of work, nodes have 128 cores, and the bandwidth ceiling is the cores that fill one node's channels (a second node brings its own channels). The two lines are the efficiencies of the same code, weak (T(1) ÷ T(p), the problem grown) and strong (S ÷ p, the problem fixed at one core's), from 1 to 256 cores.",
    )
    .goal(
        "weak90",
        "Find settings under which weak scaling holds at least 90% to 256 cores while strong scaling falls under 50%.",
        fig("scal-weak").set("f", 0).set("comm", 2).set("ceiling", 32),
        "weak90=1&strong50=1",
        "Move the ceiling to `none` (or 128, a node's own channels for all of its cores) and the communication down to 1.3 s a doubling or less, but not to zero unless you add a serial share: with nothing to lose, strong scaling is perfect too. With 1 s, a 256-core run spends 8 s communicating: weak, that is 8 s on top of 100, 92.6%; strong, it is 8 s on top of 0.39 s of work, 4.7%.

The ceiling matters to both. With 32 cores filling the channels, a full node's cores each get a quarter of their bandwidth, and that is the weak curve's drop from 32 to 128. A second node brings its own channels, so the weak curve is flat again from 128 to 256: the bend sits exactly at the node boundary, as the design step said to look for.

A serial part is nearly invisible to weak scaling: 5% of serial work stays 5 s in every run, as long as it does not grow with the problem. The same 5% is a limit of 20 for strong scaling. That is the reason a proposal shows both curves.",
    )
    .hint("A cost that is fixed a run hurts the strong curve far more than the weak one. What moves the weak curve back up?")
    .about(
        "weakeff",
        &format!(
            "A weak-scaling run of the stencil gives {} s on 1 core, {} s on 8, {} s on 64 and {} s on 512, the plate grown with the cores. What is the weak efficiency at 512 cores, in percent?",
            tidy(Q_WEAK[0].1, 2),
            tidy(Q_WEAK[1].1, 2),
            tidy(Q_WEAK[2].1, 2),
            tidy(Q_WEAK[3].1, 2),
        ),
        (weak_e * 1e3).round() / 10.0,
        0.1,
        "%",
        &format!(
            "T(1) ÷ T(512) = {} ÷ {} = {}.

Not 512 × something: in weak scaling the work grew 512-fold, so the ideal is the *same* time, and the efficiency is the time ratio itself. At 64 cores it was {}. The lost time, {} s at 512 cores, is the part to explain. With a constant halo a rank, the usual suspects are the global steps (a sum of the residual, a check for convergence), whose cost grows with log p, and the node boundaries; time them to know.",
            tidy(Q_WEAK[0].1, 2),
            tidy(Q_WEAK[3].1, 2),
            pct(weak_e),
            pct(weak_mid),
            tidy(Q_WEAK[3].1 - Q_WEAK[0].1, 1),
        ),
    )
    .text(
        r#"
**Reporting.** The table comes first: p, the time (minimum and median, with the spread), the speed-up, the efficiency and e, and for weak scaling the size at each p. Then the plot: speed-up against p on log axes with the ideal drawn as the diagonal, or time against p for weak scaling with the ideal as the flat line. Log-log axes are right for doubling core counts, and they also hide things. A factor of two looks like one tick, so an efficiency of 50% at the last point is a small gap under the diagonal; and a smooth line drawn between the points suggests measurements that were never made. Hoefler and Belli: "Only connect measurements by lines if they indicate trends and the interpolation is valid" (their rule 12). Plot the efficiency under the speed-up, on a linear axis, where losses look their size.

Then the things needed to repeat it (their rule 9: "Document all varying factors and their levels as well as the complete experimental setup"): the machine and its node type, the compiler, its version and its flags, the pinning, the input size, what was timed (the solve, or with set-up and I/O), how many runs and which statistic, and the date. For parallel times, say how the per-process times became one (their rule 10): the maximum across ranks is the honest one for a step that ends with the slowest.

David Bailey wrote the list of what not to do in 1991, as satire: "Twelve Ways to Fool the Masses When Giving Performance Results on Parallel Computers". Three of his ways are about scaling plots directly. Way 4: scale up the problem size with the number of processors, but do not mention it, so a weak curve passes for a strong one. Way 5: "Quote performance results projected to a full system", from a machine a fraction of its size. Way 11: time the parallel code on a dedicated system and the conventional one on a busy one. And his way 9 notes that you can claim a fully linear speedup by making the one-processor run slow enough.
"#,
    )
    .multi(
        "misled",
        "A slide shows a speed-up curve that runs along the ideal diagonal from 1 to 1 024 cores, on log-log axes, with a smooth line through it. Which of these, each true of how it was made, make it misleading as a claim that the code solves its problem 1 024 times sooner?",
        &[
            "The plate grew with the cores, and the slide does not say so",
            "T(1) is the parallel program run with one thread",
            "Only 1, 32 and 1 024 cores were run; the line joins them",
            "The threads were pinned with OMP_PLACES=cores and OMP_PROC_BIND=close",
            "The 512- and 1 024-core points are projected from the 256-core run",
        ],
        &[0, 1, 2, 4],
        "Four of the five. A grown plate makes it a weak curve (Bailey's way 4), and the claim is a strong one. A one-thread parallel program as T(1) is the slow baseline (Hoefler and Belli's rule 1, Bailey's way 9). Three points and a smooth line show a trend that was never measured (rule 12): the bend at a node boundary, say at 128 cores, would fall between them. Projected points are not points at all (way 5).

Pinning is what an honest study does, and it belongs in the description of the run, not in the list of faults. Note that none of the four faults shows in the curve itself: each is visible only in what the slide does not say, which is why the write-up says it.",
    )
    .text(
        r#"
**Cost, and where to run.** A cluster bills core-hours: p × T(p), whatever the cores did. Since p × T(p) = T(1) ÷ E, an efficiency of 50% doubles the bill against a perfect run, and 25% quadruples it. *Amdahl, Gustafson and the algebra of scaling* priced a deadline with that algebra. Two things change on a real machine.

The first is **the knee**: the core count beyond which the efficiency drops fast, where the measured curve leaves the ideal. Below the knee more cores are nearly free; above it each one costs more than it saves. With a budget and no deadline, run at the knee, and run several jobs at once if you have them.

The second is **the queue**. What you wait for is time to solution: the wait in the queue plus the run. A batch scheduler starts a job when enough nodes are free, and a job that asks for many nodes usually waits longer, how much longer depending on the machine and the day. So the core count that minimises time to solution is often smaller than the one that minimises run time, and both are found by measuring the curve and looking at the queue, not by asking for as much as you are allowed.

And **energy**, by name: a node draws power whether its cores work or wait, so energy to solution follows the core-hours, not the run time. A low efficiency is paid in joules as well as in budget.
"#,
    )
    .figure(
        fig("scal-bill"),
        "A job by a model: 512 hours on one core, 0.2% serial, plus 3 minutes of communication for every doubling of the cores. The upper plot is the time to solution in hours: the run (thin) and, with the queue on, the wait added; the model's queue makes a job wait 6 hours for every 128-core node it asks for, a fraction of that for fewer cores. The lower plot is the bill in core-hours, with the line at 25% above the one-core bill. Both on log axes, from 1 core to 8 nodes.",
    )
    .goal(
        "least",
        "With the queue on, find the core count that gets the result soonest.",
        fig("scal-bill").set("p", 16).set("queue", 1),
        "queue=1&least=1",
        &format!(
            "{} cores: the run takes {} h and the wait {} h, {} h to solution. 64 cores wait half as long but run {} h; 256 cores run {} h but wait {} h.

Switch the queue off and the soonest is {} cores, the most the figure offers: the run alone still shrinks all the way out. The queue moves the answer by a factor of eight. On a real machine the wait is not a formula; the scheduler's own estimate of when the job would start is the number to put here.",
            least,
            tidy(bill.run(least), 2),
            tidy(bill.wait(least), 2),
            tidy(bill.solution(least, true), 2),
            tidy(bill.run(64), 2),
            tidy(bill.run(256), 2),
            tidy(bill.wait(256), 2),
            grouped(u128::from(least_free)),
        ),
    )
    .hint("Step through the core counts and read the time to solution in the heading.")
    .number(
        "budget",
        "With the same job, what is the largest power-of-two core count whose bill stays within 25% of the one-core bill?",
        f64::from(largest),
        "cores",
        &format!(
            "{largest} cores. The one-core bill is 512 core-hours, so the limit is 640. On 64 cores the job runs {} h, which is 64 × {} = {} core-hours; on 128 cores, {} h × 128 = {} core-hours, over the line.

Going from 64 to 128 cores saves {} h of run and costs {} core-hours more. With the queue on, 128 cores is also the soonest, so the choice is a real one: an hour sooner for about 90 core-hours, which a deadline may be worth and a budget may not.",
            tidy(bill.run(64), 2),
            tidy(bill.run(64), 2),
            tidy(b64, 0),
            tidy(bill.run(128), 2),
            tidy(b128, 0),
            tidy(bill.run(64) - bill.run(128), 2),
            tidy(b128 - b64, 0),
        ),
    )
    .with(fig("scal-bill").set("p", 16))
    .hint("Bill = p × run time. Find where it first passes 1.25 × 512.")
    .text(
        r#"
**What you can do now**

- Say whether a question is strong or weak scaling, and why a request for machine time shows both.
- Design the experiment: the best serial baseline, sizes that fit at every p, powers of two to a node and then whole nodes, pinning with `OMP_PLACES` and `OMP_PROC_BIND`, `taskset` or `mpirun --bind-to core`, warm-up and repetitions.
- Fit Amdahl's f from two points and check it on a third, and read the trend of e as a serial part, an overhead or a ceiling.
- Name what bends a curve (serial part, bandwidth, communication, imbalance, clock, SMT, NUMA, noise) and the measurement that confirms each, and tell an honest superlinear point from a slow baseline.
- Compute a weak efficiency, and say how fast a problem must grow to hold its efficiency.
- Report a table and a plot that a reviewer believes, and spot the twelve ways that fool one.
- Choose the core count for a budget, a deadline or a queue.

Next: the lab, Race, steal, exchange, measure, where you fill in this lesson's table on your own machines.
"#,
    )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// `value` to at most `places` decimals, with no trailing zeros, and a
/// true minus sign.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        return "0".to_owned();
    }
    text.replace('-', "−")
}

/// `value` to three significant digits: "4.17", "0.0694", "100".
fn sig(value: f64) -> String {
    if !value.is_finite() || value == 0.0 {
        return "0".to_owned();
    }
    let places = (2.0 - value.abs().log10().floor()).clamp(0.0, 12.0) as usize;
    tidy(value * (1.0 + 1e-12), places)
}

/// A share as a percentage to three significant digits: "12.5%".
fn pct(share: f64) -> String {
    format!("{}%", sig(share * 100.0))
}

/// A share as a signed percentage to one decimal: "+1.2%", "−32.9%".
fn signed(share: f64) -> String {
    let r = (share * 1000.0).round() / 10.0;
    if r > 0.0 {
        format!("+{r:.1}%")
    } else if r < 0.0 {
        format!("−{:.1}%", -r)
    } else {
        "0.0%".to_owned()
    }
}

/// A share as a whole percentage: "94%".
fn whole_pct(share: f64) -> String {
    format!("{:.0}%", share * 100.0)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// The x of exponent `e` on a log₂ axis from 0 to `top`.
fn ax(e: f64, top: f64) -> f64 {
    (X0 + (X1 - X0) * e / top).round()
}

const X0: f64 = 56.0;
const X1: f64 = 380.0;

/// A plot's frame: the axes and labels of the p axis under it.
fn p_axis(svg: &mut Svg, top_exp: u32, y_bottom: f64, y_top: f64, every: u32) {
    svg.line((X0, y_bottom), (X1 + 4.0, y_bottom), "lf-line");
    svg.line((X0, y_bottom), (X0, y_top), "lf-line");
    for e in (0..=top_exp).step_by(every as usize) {
        let x = ax(f64::from(e), f64::from(top_exp));
        svg.line((x, y_bottom), (x, y_bottom + 4.0), "lf-line");
        svg.text(
            (x, y_bottom + 16.0),
            "lf-mid lf-small",
            &grouped(1u128 << e),
        );
    }
}

/// A path through points, skipping the ones that are not finite.
fn path(points: &[(f64, f64)]) -> String {
    let mut d = String::new();
    for (x, y) in points {
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        let cmd = if d.is_empty() { 'M' } else { 'L' };
        d.push_str(&format!("{cmd}{x:.1} {y:.1} "));
    }
    d.trim_end().to_owned()
}

// Fitting three tables.

/// The core counts of the tables.
const PS: [u32; 7] = [1, 2, 4, 8, 16, 32, 64];
/// The fixed "noise" each point carries.
const NOISE: [f64; 7] = [1.000, 1.008, 0.994, 1.005, 0.997, 1.004, 0.996];
const SET_NAMES: [&str; 3] = ["Set A", "Set B", "Set C"];
const VERDICTS: [&str; 4] = ["Not judged", "Serial part", "Overhead", "Ceiling"];
/// The right verdict of each set.
const RIGHT: [usize; 3] = [1, 2, 3];

/// The model behind set `set` at `p` cores, in seconds.
fn set_model(set: usize, p: f64) -> f64 {
    match set {
        0 => 100.0 * (0.04 + 0.96 / p),
        1 => 100.0 / p + 0.06 * (p - 1.0),
        _ => 100.0 * (0.005 + 0.995 / p.min(8.0)),
    }
}

/// The time set `set` "measured" at its `i`-th core count, to 0.01 s.
pub fn measured(set: usize, i: usize) -> f64 {
    (set_model(set, f64::from(PS[i])) * NOISE[i] * 100.0).round() / 100.0
}

/// The largest miss, over all points of set `set`, of the fit through its
/// `i`-th and `j`-th points.
pub fn worst_miss(set: usize, i: usize, j: usize) -> f64 {
    let point = |k: usize| (f64::from(PS[k]), measured(set, k));
    fit_two(point(i), point(j)).map_or(f64::NAN, |(_, a, b)| {
        (0..PS.len())
            .map(|k| {
                let (p, t) = point(k);
                ((a + b / p - t) / t).abs()
            })
            .fold(0.0, f64::max)
    })
}

/// Three tables, two points to fit through, and a verdict for each table.
#[derive(Clone, Debug)]
pub struct Fit {
    set: usize,
    a: usize,
    b: usize,
    verdicts: [usize; 3],
}

impl Fit {
    pub fn new(spec: &FigureSpec) -> Self {
        let index = |p: f64| {
            PS.iter()
                .position(|q| f64::from(*q) >= p)
                .unwrap_or(PS.len() - 1)
        };
        let set = match spec.text("set", "a") {
            "b" => 1,
            "c" => 2,
            _ => 0,
        };
        Self {
            set,
            a: index(spec.number("a", 2.0)),
            b: index(spec.number("b", 16.0)),
            verdicts: [0; 3],
        }
    }

    fn point(&self, i: usize) -> (f64, f64) {
        (f64::from(PS[i]), measured(self.set, i))
    }

    /// The fit through the two chosen points: f, a and b.
    pub fn fit(&self) -> Option<(f64, f64, f64)> {
        fit_two(self.point(self.a), self.point(self.b))
    }

    /// How far the fit misses each point, as a share of the measured time.
    pub fn misses(&self) -> Option<Vec<f64>> {
        let (_, a, b) = self.fit()?;
        Some(
            (0..PS.len())
                .map(|i| {
                    let (p, t) = self.point(i);
                    (a + b / p - t) / t
                })
                .collect(),
        )
    }

    /// The Karp-Flatt e of each point after the first.
    pub fn es(&self) -> Vec<f64> {
        let t1 = measured(self.set, 0);
        (1..PS.len())
            .map(|i| karp(t1, measured(self.set, i), f64::from(PS[i])))
            .collect()
    }

    /// How many sets carry the right verdict.
    pub fn right(&self) -> usize {
        (0..3).filter(|s| self.verdicts[*s] == RIGHT[*s]).count()
    }

    fn y(t: f64) -> f64 {
        let d = t.max(1.0).log10().min(2.1);
        (236.0 - 176.0 * d / 2.1).round()
    }
}

impl Figure for Fit {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (pa, pb) = (PS[self.a], PS[self.b]);
        let head = match self.fit() {
            Some((f, _, _)) => format!(
                "{}: the fit through {pa} and {pb} cores gives f = {}",
                SET_NAMES[self.set],
                pct(f)
            ),
            None => format!("{}: choose two different points", SET_NAMES[self.set]),
        };
        svg.text((8.0, 16.0), "lf-small lf-bold", &head);
        let line = match self.misses() {
            Some(m) => format!(
                "it misses the other points by up to {}; verdict: {}",
                pct(m.iter().fold(0.0_f64, |w, v| w.max(v.abs()))),
                VERDICTS[self.verdicts[self.set]].to_lowercase()
            ),
            None => format!(
                "verdict: {}",
                VERDICTS[self.verdicts[self.set]].to_lowercase()
            ),
        };
        svg.text((8.0, 34.0), "lf-small", &line);
        p_axis(&mut svg, 6, 236.0, 52.0, 1);
        for (t, label) in [(1.0, "1 s"), (10.0, "10 s"), (100.0, "100 s")] {
            let y = Self::y(t);
            svg.line((X0 - 4.0, y), (X0, y), "lf-line");
            svg.text((X0 - 6.0, y + 4.0), "lf-small lf-end", label);
        }
        if let Some((_, a, b)) = self.fit() {
            let pts: Vec<(f64, f64)> = (0..=48)
                .map(|k| {
                    let e = f64::from(k) / 8.0;
                    let t = a + b / e.exp2();
                    if t > 1.0 {
                        (ax(e, 6.0), Self::y(t))
                    } else {
                        (f64::NAN, f64::NAN)
                    }
                })
                .collect();
            svg.path(&path(&pts), "lf-none lf-accent-line");
        }
        for i in 0..PS.len() {
            let x = ax(i as f64, 6.0);
            let y = Self::y(measured(self.set, i));
            if i == self.a || i == self.b {
                svg.circle((x, y), 5.5, "lf-on");
            } else {
                svg.circle((x, y), 3.5, "lf-dot");
            }
        }
        svg.text((8.0, 276.0), "lf-small lf-bold", "e");
        svg.text((8.0, 298.0), "lf-small lf-bold", "miss");
        let es = self.es();
        let misses = self.misses();
        for i in 1..PS.len() {
            let x = ax(i as f64, 6.0);
            svg.text(
                (x, 276.0),
                "lf-mid lf-small",
                &signed(es[i - 1]).replace('+', ""),
            );
        }
        for i in 0..PS.len() {
            let x = ax(i as f64, 6.0);
            let text = match &misses {
                Some(_) if i == self.a || i == self.b => "fit".to_owned(),
                Some(m) => signed(m[i]),
                None => "–".to_owned(),
            };
            svg.text((x, 298.0), "lf-mid lf-small", &text);
        }
        svg.text(
            (8.0, 326.0),
            "lf-small lf-muted",
            "across: cores; up: time, log; dots: measured; line: the fit",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("set", "Table", &SET_NAMES, self.set),
            slider(
                "a",
                "First point",
                (0.0, 6.0, 1.0),
                self.a as f64,
                format!("{} cores", PS[self.a]),
            ),
            slider(
                "b",
                "Second point",
                (0.0, 6.0, 1.0),
                self.b as f64,
                format!("{} cores", PS[self.b]),
            ),
            pick("verdict", "Verdict", &VERDICTS, self.verdicts[self.set]),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("set") {
            self.set = k.min(2);
        }
        if let Some(v) = action.set("a") {
            self.a = stop(v, 0, 6) as usize;
        }
        if let Some(v) = action.set("b") {
            self.b = stop(v, 0, 6) as usize;
        }
        if let Some(k) = action.picked("verdict") {
            self.verdicts[self.set] = k.min(3);
        }
    }

    fn readout(&self) -> String {
        let es: Vec<String> = self
            .es()
            .iter()
            .map(|e| signed(*e).replace('+', ""))
            .collect();
        let fit = match (self.fit(), self.misses()) {
            (Some((f, _, _)), Some(m)) => format!(
                "Amdahl's law through {} and {} cores gives f = {} and misses the other points by up to {}",
                PS[self.a],
                PS[self.b],
                pct(f),
                pct(m.iter().fold(0.0_f64, |w, v| w.max(v.abs())))
            ),
            _ => "the two points are the same, so nothing is fitted".to_owned(),
        };
        format!(
            "{}: {fit}; e from 2 to 64 cores is {}; {} of 3 sets judged right.",
            SET_NAMES[self.set],
            es.join(", "),
            self.right()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "right" => is(want, self.right() as f64),
            "set" => want == ["a", "b", "c"][self.set],
            "pa" => is(want, f64::from(PS[self.a])),
            "pb" => is(want, f64::from(PS[self.b])),
            _ => false,
        })
    }
}

// A strong-scaling curve from a model with four causes.

/// How much faster a piece runs once it fits the cache.
const CACHE_GAIN: f64 = 1.5;
/// The exponent that means "no ceiling".
const NO_CEILING: u32 = 8;
/// The core counts of the strong curve: 2⁰ to 2⁷.
const C_TOP: u32 = 7;

/// The four causes, and where the cache starts to help.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Model {
    /// The serial share.
    pub f: f64,
    /// The cores that fill the channels; `None` for no ceiling.
    pub ceiling: Option<f64>,
    /// Seconds of communication a doubling.
    pub comm: f64,
    /// The share of the clock lost with all 128 cores busy.
    pub turbo: f64,
    /// The cores from which a piece fits the cache.
    pub cache: Option<f64>,
}

impl Model {
    /// The time on `p` cores, in seconds, of a run that takes 100 s of
    /// work on one.
    pub fn time(&self, p: f64) -> f64 {
        let clock = 1.0 - self.turbo * p.log2() / f64::from(C_TOP);
        let fits = self.cache.is_some_and(|c| p >= c);
        let rate = if fits {
            p * CACHE_GAIN
        } else {
            p.min(self.ceiling.unwrap_or(f64::INFINITY))
        };
        100.0 * self.f + 100.0 * (1.0 - self.f) / (rate * clock) + self.comm * p.log2()
    }

    pub fn speedup(&self, p: f64) -> f64 {
        self.time(1.0) / self.time(p)
    }
}

/// The strong-scaling figure: four sliders over the model.
#[derive(Clone, Debug)]
pub struct Causes {
    /// The serial share in half percent.
    f2: u32,
    ceiling: u32,
    /// Communication in tenths of a second.
    comm: u32,
    /// The turbo drop in percent.
    turbo: u32,
    cache: Option<f64>,
}

impl Causes {
    pub fn new(spec: &FigureSpec) -> Self {
        let ceiling = spec.number("ceiling", 0.0);
        let cache = spec.number("cache", 0.0);
        Self {
            f2: stop(spec.number("f", 2.0) * 2.0, 0, 40),
            ceiling: if ceiling >= 1.0 {
                stop(ceiling.log2(), 0, NO_CEILING)
            } else {
                NO_CEILING
            },
            comm: stop(spec.number("comm", 0.0) * 10.0, 0, 20),
            turbo: stop(spec.number("turbo", 0.0), 0, 30),
            cache: (cache >= 1.0).then_some(cache),
        }
    }

    pub fn model(&self) -> Model {
        Model {
            f: f64::from(self.f2) / 200.0,
            ceiling: (self.ceiling < NO_CEILING).then(|| f64::from(1u32 << self.ceiling)),
            comm: f64::from(self.comm) / 10.0,
            turbo: f64::from(self.turbo) / 100.0,
            cache: self.cache,
        }
    }

    fn ceiling_shown(&self) -> String {
        if self.ceiling < NO_CEILING {
            format!("{} cores", 1u32 << self.ceiling)
        } else {
            "none".to_owned()
        }
    }

    fn y(s: f64) -> f64 {
        let d = s.max(0.5).log2().clamp(-0.5, 8.0);
        (236.0 - 176.0 * d / 8.0).round()
    }
}

impl Figure for Causes {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let m = self.model();
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "f {}%, ceiling {}, comm {} s, turbo −{}%{}",
                tidy(m.f * 100.0, 1),
                self.ceiling_shown(),
                tidy(m.comm, 1),
                self.turbo,
                self.cache
                    .map_or(String::new(), |c| format!(", cache from {c}"))
            ),
        );
        let (s4, s64) = (m.speedup(4.0), m.speedup(64.0));
        svg.text(
            (8.0, 34.0),
            "lf-small lf-bold",
            &format!(
                "4 cores: {} ({}); 64 cores: {} ({})",
                sig(s4),
                whole_pct(s4 / 4.0),
                sig(s64),
                whole_pct(s64 / 64.0)
            ),
        );
        p_axis(&mut svg, C_TOP, 236.0, 52.0, 1);
        for s in [1u32, 4, 16, 64, 256] {
            let y = Self::y(f64::from(s));
            svg.line((X0 - 4.0, y), (X0, y), "lf-line");
            svg.text((X0 - 6.0, y + 4.0), "lf-small lf-end", &s.to_string());
        }
        svg.line(
            (ax(0.0, 7.0), Self::y(1.0)),
            (ax(7.0, 7.0), Self::y(128.0)),
            "lf-rule lf-dash",
        );
        let pts: Vec<(f64, f64)> = (0..=C_TOP)
            .map(|e| {
                let p = f64::from(1u32 << e);
                (ax(f64::from(e), 7.0), Self::y(m.speedup(p)))
            })
            .collect();
        svg.path(&path(&pts), "lf-none lf-accent-line");
        for (x, y) in &pts {
            svg.circle((*x, *y), 3.5, "lf-on");
        }
        svg.text((8.0, 284.0), "lf-small lf-bold", "E");
        for e in 0..=C_TOP {
            let p = f64::from(1u32 << e);
            let eff = m.speedup(p) / p;
            let class = if eff > 1.0 + 1e-9 {
                "lf-mid lf-small lf-good"
            } else if eff < 0.5 {
                "lf-mid lf-small lf-bad"
            } else {
                "lf-mid lf-small"
            };
            svg.text((ax(f64::from(e), 7.0), 284.0), class, &whole_pct(eff));
        }
        svg.text(
            (8.0, 318.0),
            "lf-small lf-muted",
            "across: cores; up: speed-up, log; dashed: the ideal",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let m = self.model();
        vec![
            slider(
                "f",
                "Serial share",
                (0.0, 20.0, 0.5),
                f64::from(self.f2) / 2.0,
                format!("{}%", tidy(m.f * 100.0, 1)),
            ),
            slider(
                "ceiling",
                "Bandwidth ceiling",
                (0.0, f64::from(NO_CEILING), 1.0),
                f64::from(self.ceiling),
                self.ceiling_shown(),
            ),
            slider(
                "comm",
                "Communication a doubling",
                (0.0, 2.0, 0.1),
                m.comm,
                format!("{} s", tidy(m.comm, 1)),
            ),
            slider(
                "turbo",
                "Turbo drop at 128 cores",
                (0.0, 30.0, 1.0),
                f64::from(self.turbo),
                format!("{}%", self.turbo),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("f") {
            self.f2 = stop(v * 2.0, 0, 40);
        }
        if let Some(v) = action.set("ceiling") {
            self.ceiling = stop(v, 0, NO_CEILING);
        }
        if let Some(v) = action.set("comm") {
            self.comm = stop(v * 10.0, 0, 20);
        }
        if let Some(v) = action.set("turbo") {
            self.turbo = stop(v, 0, 30);
        }
    }

    fn readout(&self) -> String {
        let m = self.model();
        let (s4, s64, s128) = (m.speedup(4.0), m.speedup(64.0), m.speedup(128.0));
        let note = if s4 > 4.0 + 1e-9 {
            "superlinear at 4, because the pieces fit the cache"
        } else {
            "not superlinear at 4"
        };
        format!(
            "Under this model the speed-up is {} on 4 cores ({} efficient, {note}), {} on 64 ({}) and {} on 128 ({}).",
            sig(s4),
            whole_pct(s4 / 4.0),
            sig(s64),
            whole_pct(s64 / 64.0),
            sig(s128),
            whole_pct(s128 / 128.0)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let m = self.model();
        all_wanted(goal, |key, want| match key {
            "cache" => is(want, self.cache.unwrap_or(0.0)),
            "super4" => flag(want, m.speedup(4.0) > 4.0 + 1e-9),
            "under64" => flag(want, m.speedup(64.0) / 64.0 < 0.5),
            _ => false,
        })
    }
}

// Weak against strong.

/// The cores of a node in the weak model.
const NODE: f64 = 128.0;
/// The core counts of the weak curve: 2⁰ to 2⁸.
const W_TOP: u32 = 8;

/// The weak and the strong time of the same code on `p` cores: a serial
/// share `f` of 100 s, communication `comm` a doubling, and `ceiling` cores
/// filling one node's channels.
pub fn weak_strong(f: f64, comm: f64, ceiling: Option<f64>, p: f64) -> (f64, f64) {
    let on_node = p.min(NODE);
    let mem = ceiling.map_or(1.0, |k| (k / on_node).min(1.0));
    let fixed = 100.0 * f + comm * p.log2();
    let weak = fixed + 100.0 * (1.0 - f) / mem;
    let strong = fixed + 100.0 * (1.0 - f) / (p * mem);
    (weak, strong)
}

/// The weak-scaling figure.
#[derive(Clone, Debug)]
pub struct Weak {
    f2: u32,
    comm: u32,
    ceiling: u32,
}

impl Weak {
    pub fn new(spec: &FigureSpec) -> Self {
        let ceiling = spec.number("ceiling", 0.0);
        Self {
            f2: stop(spec.number("f", 0.0) * 2.0, 0, 40),
            comm: stop(spec.number("comm", 0.0) * 10.0, 0, 30),
            ceiling: if ceiling >= 1.0 {
                stop(ceiling.log2(), 0, NO_CEILING)
            } else {
                NO_CEILING
            },
        }
    }

    fn parts(&self) -> (f64, f64, Option<f64>) {
        (
            f64::from(self.f2) / 200.0,
            f64::from(self.comm) / 10.0,
            (self.ceiling < 7 + 1).then(|| f64::from(1u32 << self.ceiling)),
        )
    }

    /// The weak and the strong efficiency on `p` cores.
    pub fn effs(&self, p: f64) -> (f64, f64) {
        let (f, c, k) = self.parts();
        let (w1, _) = weak_strong(f, c, k, 1.0);
        let (w, s) = weak_strong(f, c, k, p);
        (w1 / w, w1 / s / p)
    }

    fn ceiling_shown(&self) -> String {
        if self.ceiling < NO_CEILING {
            format!("{} cores", 1u32 << self.ceiling)
        } else {
            "none".to_owned()
        }
    }

    fn y(e: f64) -> f64 {
        (236.0 - 176.0 * e.clamp(0.0, 1.0)).round()
    }
}

impl Figure for Weak {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let (f, c, _) = self.parts();
        let mut svg = Svg::new();
        let (w, s) = self.effs(256.0);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!("256 cores: weak {}, strong {}", whole_pct(w), whole_pct(s)),
        );
        svg.line((8.0, 32.0), (30.0, 32.0), "lf-accent-line");
        svg.text((36.0, 36.0), "lf-small", "weak");
        svg.line((84.0, 32.0), (106.0, 32.0), "lf-bad-line");
        svg.text((112.0, 36.0), "lf-small", "strong");
        svg.text(
            (166.0, 36.0),
            "lf-small lf-muted",
            &format!(
                "f {}%, comm {} s, ceiling {}",
                tidy(f * 100.0, 1),
                tidy(c, 1),
                self.ceiling_shown()
            ),
        );
        p_axis(&mut svg, W_TOP, 236.0, 52.0, 1);
        for (e, label) in [(0.0, "0%"), (0.5, "50%"), (0.9, "90%"), (1.0, "100%")] {
            let y = Self::y(e);
            svg.line((X0 - 4.0, y), (X0, y), "lf-line");
            svg.text((X0 - 6.0, y + 4.0), "lf-small lf-end", label);
            if e > 0.0 && e < 1.0 {
                svg.line((X0, y), (X1, y), "lf-rule lf-dash");
            }
        }
        let node_x = ax(7.0, 8.0);
        svg.line((node_x, 236.0), (node_x, 60.0), "lf-rule");
        let mut weak = Vec::new();
        let mut strong = Vec::new();
        for e in 0..=W_TOP {
            let p = f64::from(1u32 << e);
            let (we, se) = self.effs(p);
            let x = ax(f64::from(e), 8.0);
            weak.push((x, Self::y(we)));
            strong.push((x, Self::y(se)));
        }
        svg.path(&path(&strong), "lf-none lf-bad-line");
        svg.path(&path(&weak), "lf-none lf-accent-line");
        for (x, y) in weak.iter().chain(&strong) {
            svg.circle((*x, *y), 3.0, "lf-on");
        }
        // On the line above its row: the first time starts under it.
        svg.text((8.0, 268.0), "lf-small lf-bold", "weak T");
        let (f, c, k) = self.parts();
        for e in (0..=W_TOP).step_by(2) {
            let p = f64::from(1u32 << e);
            let (wt, _) = weak_strong(f, c, k, p);
            svg.text(
                (ax(f64::from(e), 8.0), 284.0),
                "lf-mid lf-small",
                &format!("{} s", sig(wt)),
            );
        }
        svg.text(
            (8.0, 318.0),
            "lf-small lf-muted",
            "across: cores (a node is 128, the rule); up: efficiency",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (f, c, _) = self.parts();
        vec![
            slider(
                "f",
                "Serial share",
                (0.0, 20.0, 0.5),
                f * 100.0,
                format!("{}%", tidy(f * 100.0, 1)),
            ),
            slider(
                "comm",
                "Communication a doubling",
                (0.0, 3.0, 0.1),
                c,
                format!("{} s", tidy(c, 1)),
            ),
            slider(
                "ceiling",
                "Bandwidth ceiling a node",
                (0.0, f64::from(NO_CEILING), 1.0),
                f64::from(self.ceiling),
                self.ceiling_shown(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("f") {
            self.f2 = stop(v * 2.0, 0, 40);
        }
        if let Some(v) = action.set("comm") {
            self.comm = stop(v * 10.0, 0, 30);
        }
        if let Some(v) = action.set("ceiling") {
            self.ceiling = stop(v, 0, NO_CEILING);
        }
    }

    fn readout(&self) -> String {
        let (f, c, k) = self.parts();
        let (w, s) = self.effs(256.0);
        let (wt, _) = weak_strong(f, c, k, 256.0);
        let (w128, _) = self.effs(128.0);
        format!(
            "On 256 cores the grown problem takes {} s against 100 s on one core, a weak efficiency of {} ({} at 128), while the fixed problem runs at a strong efficiency of {}.",
            sig(wt),
            whole_pct(w),
            whole_pct(w128),
            whole_pct(s)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (w, s) = self.effs(256.0);
        all_wanted(goal, |key, want| match key {
            "weak90" => flag(want, w >= 0.9),
            "strong50" => flag(want, s < 0.5),
            _ => false,
        })
    }
}

// The bill and the queue.

/// The core counts of the bill: 2⁰ to 2¹⁰.
const B_TOP: u32 = 10;

/// A job, its cores and whether the queue counts.
#[derive(Clone, Debug)]
pub struct Bill {
    /// Hours on one core.
    t1: f64,
    f: f64,
    /// Hours of communication a doubling.
    comm: f64,
    /// Hours of waiting for every 128-core node asked for.
    wait_node: f64,
    p_exp: u32,
    queue: bool,
}

impl Bill {
    pub fn new(spec: &FigureSpec) -> Self {
        let p = spec.number("p", 16.0).max(1.0);
        Self {
            t1: 512.0,
            f: 0.002,
            comm: 0.05,
            wait_node: 6.0,
            p_exp: stop(p.log2(), 0, B_TOP),
            queue: spec.flag("queue"),
        }
    }

    pub fn p(&self) -> u32 {
        1 << self.p_exp
    }

    /// The run on `p` cores, in hours.
    pub fn run(&self, p: u32) -> f64 {
        let p = f64::from(p);
        self.t1 * (self.f + (1.0 - self.f) / p) + self.comm * p.log2()
    }

    /// The wait in the queue for `p` cores, in hours.
    pub fn wait(&self, p: u32) -> f64 {
        self.wait_node * f64::from(p) / 128.0
    }

    /// The time to solution, with or without the queue.
    pub fn solution(&self, p: u32, queue: bool) -> f64 {
        self.run(p) + if queue { self.wait(p) } else { 0.0 }
    }

    /// The bill in core-hours.
    pub fn bill(&self, p: u32) -> f64 {
        f64::from(p) * self.run(p)
    }

    /// The core count with the least time to solution.
    pub fn least(&self, queue: bool) -> u32 {
        (0..=B_TOP)
            .map(|e| 1u32 << e)
            .min_by(|a, b| {
                self.solution(*a, queue)
                    .total_cmp(&self.solution(*b, queue))
            })
            .unwrap_or(1)
    }

    /// The largest core count whose bill is within 25% of one core's.
    pub fn largest_within(&self) -> u32 {
        (0..=B_TOP)
            .map(|e| 1u32 << e)
            .filter(|p| self.bill(*p) <= 1.25 * self.bill(1))
            .max()
            .unwrap_or(1)
    }

    fn y_time(h: f64) -> f64 {
        let d = h.max(1.0).log10().min(3.0);
        (156.0 - 104.0 * d / 3.0).round()
    }

    fn y_bill(ch: f64) -> f64 {
        let d = ch.log10().clamp(2.6, 3.4);
        (286.0 - 88.0 * (d - 2.6) / 0.8).round()
    }
}

impl Figure for Bill {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let p = self.p();
        let mut svg = Svg::new();
        let head = if self.queue {
            format!(
                "{} cores: waits {} h, runs {} h, {} h to solution",
                grouped(u128::from(p)),
                tidy(self.wait(p), 2),
                tidy(self.run(p), 2),
                tidy(self.solution(p, true), 2)
            )
        } else {
            format!(
                "{} cores: runs {} h (queue not counted)",
                grouped(u128::from(p)),
                tidy(self.run(p), 2)
            )
        };
        svg.text((8.0, 16.0), "lf-small lf-bold", &head);
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "bill {} core-hours, {} of one core's",
                grouped(self.bill(p).round() as u128),
                whole_pct(self.bill(p) / self.bill(1))
            ),
        );
        // The time panel.
        svg.line((X0, 156.0), (X1 + 4.0, 156.0), "lf-line");
        svg.line((X0, 156.0), (X0, 48.0), "lf-line");
        for (h, label) in [
            (1.0, "1 h"),
            (10.0, "10 h"),
            (100.0, "100 h"),
            (1000.0, "1000 h"),
        ] {
            let y = Self::y_time(h);
            svg.line((X0 - 4.0, y), (X0, y), "lf-line");
            svg.text((X0 - 6.0, y + 4.0), "lf-small lf-end", label);
        }
        let xs = |e: u32| ax(f64::from(e), f64::from(B_TOP));
        let run: Vec<(f64, f64)> = (0..=B_TOP)
            .map(|e| (xs(e), Self::y_time(self.run(1 << e))))
            .collect();
        svg.path(&path(&run), "lf-none lf-line lf-thin");
        if self.queue {
            let total: Vec<(f64, f64)> = (0..=B_TOP)
                .map(|e| (xs(e), Self::y_time(self.solution(1 << e, true))))
                .collect();
            svg.path(&path(&total), "lf-none lf-accent-line");
        }
        svg.circle(
            (xs(self.p_exp), Self::y_time(self.solution(p, self.queue))),
            5.0,
            "lf-on",
        );
        // The bill panel.
        p_axis(&mut svg, B_TOP, 286.0, 190.0, 2);
        for (ch, label) in [(512.0, "512"), (1024.0, "1024"), (2048.0, "2048")] {
            let y = Self::y_bill(ch);
            svg.line((X0 - 4.0, y), (X0, y), "lf-line");
            svg.text((X0 - 6.0, y + 4.0), "lf-small lf-end", label);
        }
        let line = Self::y_bill(1.25 * self.bill(1));
        svg.line((X0, line), (X1, line), "lf-rule lf-dash");
        svg.text((X1, line - 4.0), "lf-small lf-end lf-muted", "+25%");
        let bill: Vec<(f64, f64)> = (0..=B_TOP)
            .map(|e| (xs(e), Self::y_bill(self.bill(1 << e))))
            .collect();
        svg.path(&path(&bill), "lf-none lf-accent-line");
        svg.circle((xs(self.p_exp), Self::y_bill(self.bill(p))), 5.0, "lf-on");
        svg.text((8.0, 178.0), "lf-small lf-muted", "core-hours");
        svg.text(
            (8.0, 326.0),
            "lf-small lf-muted",
            "across: cores; up: hours (top), core-hours (bottom), log",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "p",
                "Cores",
                (0.0, f64::from(B_TOP), 1.0),
                f64::from(self.p_exp),
                grouped(u128::from(self.p())),
            ),
            toggle("queue", "Count the queue", self.queue),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("p") {
            self.p_exp = stop(v, 0, B_TOP);
        }
        if action.pressed() == Some("queue") {
            self.queue = !self.queue;
        }
    }

    fn readout(&self) -> String {
        let p = self.p();
        let best = self.least(self.queue);
        let queue = if self.queue {
            format!("waits {} h and ", tidy(self.wait(p), 2))
        } else {
            String::new()
        };
        format!(
            "On {} cores the job {queue}runs {} h, {} h to solution, for {} core-hours, {} of the one-core bill; the soonest result {} is on {} cores.",
            grouped(u128::from(p)),
            tidy(self.run(p), 2),
            tidy(self.solution(p, self.queue), 2),
            grouped(self.bill(p).round() as u128),
            whole_pct(self.bill(p) / self.bill(1)),
            if self.queue {
                "with the queue"
            } else {
                "without the queue"
            },
            grouped(u128::from(best))
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "queue" => flag(want, self.queue),
            "least" => flag(want, self.p() == self.least(self.queue)),
            "p" => is(want, f64::from(self.p())),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = scaling();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert!((9..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 3);
        let figures = steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three texts in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(steps.get(i + 1), Some(Step::Question(_))), "{i}");
            }
        }
        let number = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .and_then(|q| match q.answer {
                    Answer::Number { value, .. } => Some(value),
                    _ => None,
                })
        };
        assert_eq!(number(".table"), Some(2.14));
        assert_eq!(number(".fitf"), Some(4.09));
        assert_eq!(number(".weakeff"), Some(83.3));
        assert_eq!(number(".budget"), Some(64.0));
        assert!(!lesson.steps.iter().any(|s| match s {
            Step::Text { body } => body.contains("{RUN}") || body.contains("\nRUN\n"),
            _ => false,
        }));
    }

    #[test]
    fn the_numbers_of_the_text() {
        // The stated table: e on 4, 16 and 64 cores, rising.
        let k: Vec<f64> = Q_TABLE
            .iter()
            .skip(1)
            .map(|(p, t)| karp(120.0, *t, *p))
            .collect();
        assert!((k[0] - 0.00111).abs() < 1e-4, "{k:?}");
        assert!((k[1] - 0.00533).abs() < 1e-4, "{k:?}");
        assert!((k[2] - 0.02138).abs() < 1e-4, "{k:?}");
        // The fit of set A through 4 and 32 cores, and its check at 64.
        let (f, a, b) = fit_two((4.0, measured(0, 2)), (32.0, measured(0, 5))).unwrap();
        assert!((f - 0.04094).abs() < 1e-4, "{f}");
        let miss = (a + b / 64.0 - measured(0, 6)) / measured(0, 6);
        assert!((miss - 0.012).abs() < 0.001, "{miss}");
        // The run: the minima are the ones printed, and the readings of them.
        let names = ["serial  ", "1 thread", "2 threads"];
        for (plate, mins) in MINS.iter().enumerate() {
            for (k, min) in mins.iter().enumerate() {
                let line = format!("{:9} min {min:8.1} ms", names[k]);
                assert!(RUN.contains(&line), "{plate}: {line}");
            }
        }
        assert!((MINS[0][1] / MINS[0][0] - 51.0).abs() < 1.0);
        assert!(MINS.iter().all(|m| m[2] > m[0]));
        for (m, sweeps) in MINS.iter().zip(SWEEPS) {
            let fork = (m[1] - m[0]) / sweeps * 1000.0;
            assert!((90.0..150.0).contains(&fork), "{fork}");
        }
        assert!(PROGRAM.contains("fn run(") && PROGRAM.contains("black_box"));
        // The weak question.
        assert!((Q_WEAK[0].1 / Q_WEAK[3].1 - 0.8333).abs() < 1e-4);
        // LUMI and JUPITER.
        assert_eq!(LUMI_NODES * LUMI_CORES, 262_144);
        assert_eq!(JUPITER_NODES * JUPITER_CORES, 1_694_592);
        assert!((LUMI_SOCKET_GBS / 24.0 - 8.53).abs() < 0.01);
        // The isoefficiency claim: halo over work at fixed N/√p is constant.
        let ratio = |n: f64, p: f64| (4.0 * n / p.sqrt() * p) / (n * n);
        assert!((ratio(1024.0, 16.0) - ratio(2048.0, 64.0)).abs() < 1e-12);
    }

    #[test]
    fn the_tables_have_their_shapes() {
        let fit = |s: usize| {
            let mut f = Fit::new(&fig("scal-fit"));
            f.act(&choose("set", s));
            f
        };
        // A: e level near 4% from 4 cores on.
        let a = fit(0).es();
        assert!(a[1..].iter().all(|e| (e - 0.04).abs() < 0.0025), "{a:?}");
        assert!((a[0] - 0.0484).abs() < 0.001);
        // B: e climbing from 8 cores on, and the time rising at 64.
        let b = fit(1).es();
        assert!(b[2] < b[3] && b[3] < b[4] && b[4] < b[5], "{b:?}");
        assert!(measured(1, 6) > measured(1, 5));
        // C: flat from 8 cores, e jumping.
        let c = fit(2).es();
        assert!(c[2] < 0.01 && c[3] > 0.07 && c[5] > 0.11, "{c:?}");
        assert!((measured(2, 4) - 12.9).abs() < 0.01);
        // Fits through points far apart predict the rest within 2%; through
        // neighbours they do not.
        for (i, pi) in PS.iter().enumerate() {
            for (j, pj) in PS.iter().enumerate() {
                if *pj >= 8 * pi {
                    assert!(worst_miss(0, i, j) < 0.0205, "{i} {j}");
                }
            }
        }
        assert!(worst_miss(0, 0, 1) > 0.15);
        let mut f = fit(0);
        f.act(&set("a", 0.0));
        f.act(&set("b", 6.0));
        assert!(f.misses().unwrap().iter().all(|m| m.abs() < 0.01));
        // B through 4 and 16 misses 64 by half.
        let mut f = fit(1);
        f.act(&set("a", 2.0));
        f.act(&set("b", 4.0));
        assert!((f.misses().unwrap()[6] + 0.501).abs() < 0.002);
        // The same point twice fits nothing.
        f.act(&set("b", 2.0));
        assert!(f.fit().is_none() && f.misses().is_none());
        assert!(f.draw().contains("choose two different points"));
    }

    #[test]
    fn the_verdicts_are_a_goal() {
        let mut f = Fit::new(&fig("scal-fit"));
        assert!(!f.reached("right=3"));
        f.act(&choose("verdict", 1));
        f.act(&choose("set", 1));
        f.act(&choose("verdict", 3));
        assert_eq!(f.right(), 1);
        f.act(&choose("verdict", 2));
        f.act(&choose("set", 2));
        f.act(&choose("verdict", 3));
        assert!(f.reached("right=3"));
        assert!(f.readout().contains("3 of 3 sets judged right"));
        let f = Fit::new(&fig("scal-fit").set("a", 4).set("b", 32));
        assert!(f.reached("pa=4&pb=32"));
        assert!(f.draw().contains("f = 4.09%"));
    }

    #[test]
    fn the_causes_model() {
        let base = Model {
            f: 0.0,
            ceiling: None,
            comm: 0.0,
            turbo: 0.0,
            cache: None,
        };
        assert!((base.speedup(64.0) - 64.0).abs() < 1e-9);
        // A ceiling stops the speed-up.
        let ceil = Model {
            ceiling: Some(8.0),
            ..base
        };
        assert!((ceil.speedup(64.0) - 8.0).abs() < 1e-9);
        // The turbo drop costs its share at 128 cores.
        let turbo = Model { turbo: 0.2, ..base };
        assert!((turbo.speedup(128.0) - 128.0 * 0.8).abs() < 1e-9);
        // The cache makes 4 cores give 6.
        let cache = Model {
            cache: Some(4.0),
            ..base
        };
        assert!((cache.speedup(4.0) - 6.0).abs() < 1e-9);
        // The numbers of the goal's explanation.
        let three = Model {
            f: 0.03,
            cache: Some(4.0),
            ..base
        };
        assert!((three.speedup(4.0) - 5.22).abs() < 0.01);
        assert!((three.speedup(64.0) - 24.9).abs() < 0.1);
        let comm = Model {
            comm: 1.0,
            cache: Some(4.0),
            ..base
        };
        assert!((comm.speedup(4.0) - 5.36).abs() < 0.01);
        assert!((comm.speedup(64.0) - 14.2).abs() < 0.1);
    }

    #[test]
    fn the_superlinear_goal_is_reachable() {
        let spec = fig("scal-causes")
            .set("cache", 4)
            .set("f", 0)
            .set("turbo", 10);
        let goal = "cache=4&super4=1&under64=1";
        let mut c = Causes::new(&spec);
        assert!(!c.reached(goal));
        assert!(c.reached("cache=4&super4=1"));
        c.act(&set("f", 3.0));
        assert!(c.reached(goal), "{}", c.readout());
        let mut c = Causes::new(&spec);
        c.act(&set("comm", 1.0));
        assert!(c.reached(goal));
        // Without the cache there is no superlinear point.
        let mut c = Causes::new(&fig("scal-causes"));
        c.act(&set("f", 0.0));
        assert!(!c.reached("super4=1"));
        assert!(c.draw().contains("4 cores: 4 (100%)"));
    }

    #[test]
    fn the_weak_goal_is_reachable() {
        let spec = fig("scal-weak")
            .set("f", 0)
            .set("comm", 2)
            .set("ceiling", 32);
        let mut w = Weak::new(&spec);
        assert!(!w.reached("weak90=1&strong50=1"));
        // The ceiling: weak drops from 32 to 128 cores and is flat to 256.
        let (w32, _) = w.effs(32.0);
        let (w128, _) = w.effs(128.0);
        let (w256, _) = w.effs(256.0);
        assert!(
            w128 < w32 && (w256 - w128).abs() < 0.03,
            "{w32} {w128} {w256}"
        );
        w.act(&set("ceiling", 8.0));
        w.act(&set("comm", 1.0));
        assert!(w.reached("weak90=1&strong50=1"), "{}", w.readout());
        let mut edge = w.clone();
        edge.act(&set("comm", 1.3));
        assert!(edge.reached("weak90=1&strong50=1"));
        edge.act(&set("comm", 1.4));
        assert!(!edge.reached("weak90=1"));
        edge.act(&set("comm", 0.0));
        assert!(!edge.reached("strong50=1"));
        let (we, se) = w.effs(256.0);
        assert!((we - 100.0 / 108.0).abs() < 1e-9);
        assert!((se - 100.0 / (8.0 + 100.0 / 256.0) / 256.0).abs() < 1e-9);
        // A serial part hardly touches weak scaling, and caps strong.
        let (w5, s5) = weak_strong(0.05, 0.0, None, 256.0);
        assert!((w5 - 100.0).abs() < 1e-9 && 100.0 / s5 < 20.0);
        assert!(w.draw().contains("weak 93%"));
    }

    #[test]
    fn the_bill() {
        let b = Bill::new(&fig("scal-bill"));
        assert!((b.run(64) - 9.308).abs() < 0.001, "{}", b.run(64));
        assert!((b.run(128) - 5.366).abs() < 0.001, "{}", b.run(128));
        assert!((b.bill(64) - 595.7).abs() < 0.1);
        assert!((b.bill(128) - 686.9).abs() < 0.1);
        assert_eq!(b.largest_within(), 64);
        assert_eq!(b.least(true), 128);
        assert_eq!(b.least(false), 1024);
        assert!((b.solution(128, true) - 11.366).abs() < 0.001);
        assert!((b.solution(64, true) - 12.308).abs() < 0.001);
        let spec = fig("scal-bill").set("p", 16).set("queue", 1);
        let mut f = Bill::new(&spec);
        assert!(!f.reached("queue=1&least=1"));
        f.act(&set("p", 7.0));
        assert!(f.reached("queue=1&least=1"), "{}", f.readout());
        f.act(&Action::Press("queue".to_owned()));
        assert!(!f.reached("queue=1&least=1"));
        assert!(f.draw().contains("queue not counted"));
        f.act(&set("p", 10.0));
        assert!(f.reached("queue=0&least=1"));
    }

    #[test]
    fn the_drawings_stay_inside() {
        let figures: Vec<Box<dyn Figure>> = vec![
            Box::new(Fit::new(&fig("scal-fit"))),
            Box::new(Causes::new(&fig("scal-causes"))),
            Box::new(Weak::new(&fig("scal-weak"))),
            Box::new(Bill::new(&fig("scal-bill"))),
        ];
        for f in figures {
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340);
            let svg = f.draw();
            for attr in ["x=\"", "cx=\"", "x1=\"", "x2=\""] {
                for part in svg.split(attr).skip(1) {
                    let v: f64 = part.split('"').next().unwrap().parse().unwrap();
                    assert!((0.0..=400.0).contains(&v), "{attr}{v}");
                }
            }
            assert!(!f.readout().is_empty() && f.readout().ends_with('.'));
        }
    }
}
