//! Lesson 7: checkpoints and burst buffers.
//!
//! Its figures: the expected waste of a run against its checkpoint
//! interval, with one seeded run of failures beside it; a burst buffer
//! absorbing a 840 GB checkpoint at flash speed and draining it to the
//! parallel filesystem while the job computes; and a checkpoint's size,
//! time and waste for a model, a node count and the bandwidth the job gets.
//!
//! The intervals are Young's (CACM 17(9), 1974: T_c = √(2 T_s T_f), read in
//! the scanned article's text) and Daly's (FGCS 22(3), 2006, eq. 37, read in
//! the article's text, whose glyphs had to be put back from its own
//! definitions; the formula as written here agrees with the exact optimum
//! of eq. 20 to within 0.01 s at δ = 60 s and M = 24 h, a test checks it).
//! The expected wall time is Daly's eq. 20, M e^(R/M) (e^((τ+δ)/M) − 1)
//! per τ of work, for exponential failures that may strike during work,
//! checkpoint and restart alike. Slurm's burst buffer plugins are from the
//! documentation at tag slurm-26-11-0-1 (`doc/html/burst_buffer.shtml`),
//! not run. The machines' pages (LUMI, Jülich, CINECA, MPCDF) and the
//! PyTorch 2.15, SCR and DAOS 2.8 documentation were read on 10 December
//! 2026. The laptop numbers are Run 16 of the laptop runs, on laptopthree,
//! 10 December 2026. Every rate and size inside a figure is the model's
//! choice.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![bursts()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "bb-interval" => Box::new(Interval::new(spec)),
        "bb-drain" => Box::new(Drain::new(spec)),
        "bb-size" => Box::new(Size::new(spec)),
        _ => return None,
    })
}

const HOUR: f64 = 3600.0;
const DAY: f64 = 24.0 * HOUR;
/// Hours in a year of 365 days.
const YEAR_H: f64 = 8760.0;
/// Bytes a parameter: fp32 weights and Adam's two moments (the course's
/// assumption).
const BYTES_PER_PARAM: f64 = 12.0;
/// GB/s of one node's link: 100 Gb/s, as in lesson 5's model.
const LINK: f64 = 12.5;

// The rules the lesson and the figures use.

/// Young's interval: √(2δM).
fn young(delta: f64, m: f64) -> f64 {
    (2.0 * delta * m).sqrt()
}

/// Daly's higher-order estimate (2006, eq. 37): the compute time between
/// checkpoints.
fn daly(delta: f64, m: f64) -> f64 {
    if delta >= 2.0 * m {
        m
    } else {
        let x = delta / (2.0 * m);
        (2.0 * delta * m).sqrt() * (1.0 + x.sqrt() / 3.0 + x / 9.0) - delta
    }
}

/// The first-order waste: checkpoint time over the interval, plus half an
/// interval lost per failure.
fn first_order(tau: f64, delta: f64, m: f64) -> f64 {
    delta / tau + tau / (2.0 * m)
}

/// Expected wall time per second of work (Daly's eq. 20 over T_s), for an
/// interval `tau`, checkpoint `delta`, restart `r`, failures exponential
/// with mean `m`.
fn wall_per_work(tau: f64, delta: f64, m: f64, r: f64) -> f64 {
    m * (r / m).exp() * ((tau + delta) / m).exp_m1() / tau
}

/// The share of wall time that is not work.
fn waste(tau: f64, delta: f64, m: f64, r: f64) -> f64 {
    1.0 - 1.0 / wall_per_work(tau, delta, m, r)
}

/// The interval that minimises the expected wall time (R does not move
/// it: e^(R/M) is a constant factor). A golden-section search on ln τ.
fn optimum(delta: f64, m: f64) -> f64 {
    let (mut lo, mut hi) = (0.0_f64, (100.0 * m).ln());
    for _ in 0..200 {
        let a = lo + (hi - lo) * 0.381_966;
        let b = lo + (hi - lo) * 0.618_034;
        if wall_per_work(a.exp(), delta, m, 0.0) < wall_per_work(b.exp(), delta, m, 0.0) {
            hi = b;
        } else {
            lo = a;
        }
    }
    ((lo + hi) / 2.0).exp()
}

/// A job's mean time between failures from its nodes', if the nodes fail
/// independently.
fn job_mtbf(node: f64, nodes: f64) -> f64 {
    node / nodes
}

#[allow(clippy::too_many_lines)]
fn bursts() -> Lesson {
    let small = 1.3e9 * BYTES_PER_PARAM;
    let big = 70e9 * BYTES_PER_PARAM;
    let per_ost = big / 32.0;
    let busy_s = per_ost / 1.875e9;
    let (d60, m24) = (60.0, DAY);
    let y60 = young(d60, m24);
    let dl60 = daly(d60, m24);
    let w60 = first_order(y60, d60, m24);
    let exact60 = waste(optimum(d60, m24), d60, m24, d60);
    let yq = young(300.0, 12.0 * HOUR);
    let dq = daly(300.0, 12.0 * HOUR);
    let mq = job_mtbf(5.0 * YEAR_H, 1000.0);
    let start = Interval::of(60, 24, 120);
    let near = Interval::of(60, 24, 53);
    let over = Interval::smallest_delta_over(0.20, 24);
    let m_over = 24.0 * HOUR;
    let d_over = f64::from(over);
    let drain_need = Drain::sustained(10);
    let local_m = job_mtbf(YEAR_H, 512.0) * HOUR;
    let local_tau = young(1.0, local_m);
    let size_goal = Size::smallest_bw(2, 512, 0);
    Lesson::new("storage", "bursts", "Checkpoints and burst buffers", 45)
        .summary("Compute a checkpoint's size and its time at the bandwidth a job really gets, size the checkpoint interval by Young's and Daly's rules and the waste that follows, say when a burst buffer helps and how fast it must drain, and recognise the fast tiers, Slurm directives and libraries that put one in front of a parallel filesystem.")
        .text(&format!(
            r#"
Lesson 6 ended with the storage under a training run's checkpoints. What goes into a checkpoint and how a framework writes it is the subject of the lesson "Checkpoints, restarts and preemption" in the course *Distributed training*. This lesson is what the storage sees: every rank writing at once, at fixed intervals, while the job stands still, and the files read back only after a failure.

The course's example, 1.3 billion parameters with fp32 weights and Adam's two moments, 12 bytes a parameter, is {} GB; on 64 ranks, {} MB a rank. A 70-billion-parameter model is {} GB. Lesson 4 put that through a whole LUMI-P filesystem at its rated 240 GB/s: {} s, if the job had all of it, which it never has.
"#,
            tidy(small / 1e9, 1),
            tidy(small / 64.0 / 1e6, 0),
            tidy(big / 1e9, 0),
            tidy(big / 240e9, 1),
        ))
        .text(
            r#"
**The time of a checkpoint**, δ, is its size over the bandwidth the job really gets, and lesson 5 said what limits that: the job's share of each target, the targets its files are on, and the slowest of them, since the checkpoint is done only when its last byte is. The ranks' links to the network cap it too (lesson 5 gave a client 12.5 GB/s, 100 Gb/s). For as long as δ lasts, the GPUs wait: a synchronous checkpoint is time the machine computes nothing.
"#,
        )
        .number(
            "slowost",
            "The 70B model's 840 GB checkpoint is written as one file per rank, spread so evenly over the 32 OSTs of one LUMI-P filesystem that each OST holds the same share. Lesson 5's model: a free OST gives the job 7.5 GB/s, one shared with three other jobs a quarter of that. One OST is shared; the rest are free. How many seconds does the checkpoint take?",
            busy_s,
            "s",
            &format!(
                "{} s. Each OST holds 840 / 32 = {} GB. The free ones finish in {} s, the shared one at 1.875 GB/s takes {} s, and the checkpoint is not done until it is.\n\nThe tempting 3.5 s is the whole filesystem's 240 GB/s; the tempting {} s takes the average of 31 free and one shared OST, as if the free ones could help the slow one. With a file per rank and stripe count 1 (LUMI's advice for this pattern, lesson 5), a rank's file is on one OST (set with `lfs setstripe -c 1`: since May 2026 LUMI's default layout stripes a file over 4 OSTs past 256 MB, lesson 5) and nobody else can write its bytes.",
                tidy(busy_s, 1),
                tidy(per_ost / 1e9, 2),
                tidy(per_ost / 7.5e9, 1),
                tidy(busy_s, 1),
                tidy(big / ((31.0 * 7.5 + 1.875) * 1e9), 2),
            ),
        )
        .hint("Size per OST, then the time of the slowest OST.")
        .text(
            r#"
**Failures.** A job of many nodes fails when any one of them does. If each node fails at random, independently of the others, with a mean time between failures M_node (an exponential distribution, no memory: the next failure is as near after an hour without one as after a minute), the first failure among N nodes is exponential too, with mean M = M_node / N. A thousand nodes that each fail once in a few years make a job that fails every day or two. Independence is an assumption: a power or cooling fault, a switch or a bad software update takes many nodes at once, and then M is shorter.

After a failure the job restarts from its last checkpoint. Slurm requeues a batch job whose node fails unless the job used `--no-requeue` or the site set `JobRequeue=0` (the default is 1; *Schedulers: Slurm and Kubernetes*, "Slurm from the inside: daemons and their state"), and `sbatch`'s manual (26.11) says: "When a job is requeued, the batch script is initiated from its beginning with the same job ID." The job reads the checkpoint back and recomputes everything since it was written.
"#,
        )
        .about(
            "jobmtbf",
            "Suppose each node of a cluster fails on average once in 5 years (43 800 hours), independently of the others. What is the mean time between failures of a job on 1 000 nodes, in hours?",
            mq,
            0.1,
            "h",
            &format!(
                "{} hours, under two days: 43 800 / 1 000. With exponential failures, the minimum of N independent ones is exponential with N times the rate.\n\nThe tempting 5 years ignores that any node's failure stops the job; the tempting answer of 43 800 × 1 000 hours has it backwards, as if the nodes were spares for each other. Double the nodes and M halves, which, as the next steps show, raises the share of the machine lost to checkpoints and failures.",
                tidy(mq, 1)
            ),
        )
        .hint("Any one node's failure stops the job: the rates add.")
        .text(&format!(
            r#"
**Young's interval.** Checkpoint too often and δ eats the run; too rarely and each failure throws away more work. J. W. Young (CACM 17(9), 1974) took failures as "a Poisson process" with mean time T_f between them, a time T_s to save a checkpoint, and failures that may strike during the work or the save. Assuming T_s much smaller than T_f (his condition, paraphrased here from the scanned text) and dropping a term T_s² as of second order, he got the interval of computation between checkpoints

τ = √(2δM)    (Young's T_c = √(2 T_s T_f))

with no time for the restart itself. For δ = 60 s and M = 24 h: √(2 × 60 × 86 400) = {} s, {} minutes.

**Daly's** (FGCS 22(3), 2006) counts failures during the checkpoint and the restart too. For τ, "the optimum compute time between writing checkpoint files", δ the checkpoint time and M "the mean time to interrupt", his eq. 37 is

τ = √(2δM) × [1 + (1/3) √(δ/2M) + (1/9) (δ/2M)] − δ    for δ < 2M, and τ = M for δ ≥ 2M,

which he states keeps the error in the total run time under 0.2%. The restart time R drops out of it. Here it gives {} s. The two differ by {} s at this δ; they part where δ is a sizeable share of M.

The share of time wasted, to first order, is δ/τ for the checkpoints plus τ/(2M) for the work lost per failure, on average half an interval (a standard first-order estimate, derived here: Daly's §2 cost function with no restart and the checkpoint left out of the lost work). It holds for τ + δ ≪ M and ignores the restart and failures during checkpoints. At Young's τ both terms are equal, and the waste is √(2δ/M): {}% here. The figure uses Daly's exact expected run time instead (his eq. 20), which for the same case and a restart as long as δ gives {}% at the optimum.
"#,
            tidy(y60, 0),
            tidy(y60 / 60.0, 1),
            tidy(dl60, 0),
            tidy(y60 - dl60, 0),
            tidy(w60 * 100.0, 2),
            tidy(exact60 * 100.0, 2),
        ))
        .about(
            "young",
            "A job writes a checkpoint in δ = 5 minutes and fails on average every 12 hours. What interval between checkpoints does Young's rule give, in seconds?",
            yq,
            15.0,
            "s",
            &format!(
                "About {} s, {} minutes: √(2 × 300 × 43 200) = √25 920 000. Daly's estimate is {} s: he subtracts δ, since his τ counts only computing, and adds a correction that grows with δ/M.\n\nThe tempting {} s forgets the factor 2; the tempting {} s puts δ and M in different units (5 minutes against 43 200 seconds).",
                tidy(yq, 0),
                tidy(yq / 60.0, 0),
                tidy(dq, 0),
                tidy((300.0_f64 * 43_200.0).sqrt(), 0),
                tidy((2.0_f64 * 5.0 * 43_200.0).sqrt(), 0),
            ),
        )
        .hint("Both times in seconds, then √(2δM).")
        .figure(
            fig("bb-interval"),
            "The curve is the expected waste against the interval τ (a log scale from 1 minute to 12 hours), from Daly's eq. 20: exponential failures with mean M that may strike during work, checkpoint or restart, and a restart as long as δ (the model's choice: reading back takes as long as writing). The dashed line is Young's τ, the dot the curve's minimum, the solid line your τ. Below, one run of 7 days of work with failures drawn from a seeded exponential (press New failures for another): each red tick a failure, and the run's time split into work, checkpoints, lost work and restarts. The model has no other cause of delay.",
        )
        .goal(
            "nearopt",
            "With δ = 60 s and M = 24 h, set the interval within 5% of the one that minimises the expected waste.",
            fig("bb-interval"),
            "delta=60&mtbf=24&nearopt=1",
            &format!(
                "51 to 55 minutes; the minimum is at {} minutes, Daly's value. Young's {} minutes is inside the band too: at this δ/M the two rules agree to 1.3%. The curve is flat near its minimum: at 53 minutes the expected waste is {}%, at the 120 minutes you started from {}%. Getting the interval roughly right matters; getting it exactly right hardly does.\n\nThe seeded runs scatter around the curve: in a week of work with M = 24 h there are only about seven failures, and where in an interval each one falls decides the lost work. Press New failures a few times to see the spread.",
                tidy(optimum(d60, m24) / 60.0, 1),
                tidy(y60 / 60.0, 1),
                tidy(near.expected() * 100.0, 2),
                tidy(start.expected() * 100.0, 2),
            ),
        )
        .hint("Slide τ until your line sits on the dot.")
        .goal(
            "waste20",
            "Keep M = 24 h. Raise the checkpoint time until the waste is above 20% even at the best interval.",
            fig("bb-interval"),
            "mtbf=24&minwaste_over=20",
            &format!(
                "From δ = {} s, about {} minutes, on: the best interval, {} minutes, still wastes {}%. Young's rule would give {} minutes there, Daly's {}; the first-order waste √(2δ/M) says {}%, and the model, which charges a restart as long as δ for every failure, says more.\n\nThe rules part as δ grows against M. At δ = M/2 Young gives τ = M, Daly 0.69 M, and the model's own minimum is at 0.70 M (the lesson's tests check all three); Daly's eq. 38 puts the first-order form √(2δM) − δ within 5% of the best run time up to δ = M/2. No interval rescues a job whose checkpoint takes half an hour when it fails daily: only a shorter δ or a longer M does.",
                over,
                tidy(d_over / 60.0, 0),
                tidy(optimum(d_over, m_over) / 60.0, 0),
                tidy(waste(optimum(d_over, m_over), d_over, m_over, d_over) * 100.0, 2),
                tidy(young(d_over, m_over) / 60.0, 0),
                tidy(daly(d_over, m_over) / 60.0, 0),
                tidy((2.0 * d_over / m_over).sqrt() * 100.0, 1),
            ),
        )
        .hint("Set M to 24 h and slide δ up while watching the waste at the dot.")
        .text(
            r#"
**Why burst buffers exist.** The chain is now plain: the job's bandwidth sets δ, δ sets τ, and both set the share of the machine wasted, √(2δ/M) to first order. Doubling the nodes halves M, so to keep the waste the same δ must halve too: the bandwidth must double. Disks do not keep up with that, and a parallel filesystem is sized for its average load, not for every node writing at once.

A **burst buffer** is a fast tier in front of the slow one. Liu et al. ("On the Role of Burst Buffers in Leadership-class Storage Systems", MSST 2012; its abstract, as OpenAlex indexes it, since the paper could not be opened from here) describe "a tier of solid-state burst buffers" that "absorb application I/O requests", and find that they "can reduce the amount of external storage bandwidth required to meet a desired application perceived throughput goal". The job writes its checkpoint into flash quickly, δ shrinks, and the buffer **drains** it to the parallel filesystem while the job computes. It only works if each drain finishes before the next checkpoint arrives: over an interval the slow tier must take a whole checkpoint, a bandwidth of at least size over interval.
"#,
        )
        .text(
            r#"
**Fast tiers on European machines**, from their operators' pages, read on 10 December 2026:

- **LUMI**: LUMI-F, 8 PB of flash with "an aggregate bandwidth of 1 740 GB/s", beside each LUMI-P filesystem's 240 GB/s, 7.25 times as fast; and "The flash storage backed by LUMI-F is billed at a 3x rate compared to the main storage". "There is no local storage on the compute nodes in LUMI-G" (and LUMI-C's page says the same of LUMI-C); "The `/tmp` directory on the compute nodes resides in memory", and "The memory used for `/tmp` is included in the job memory allocation."
- **JUPITER** (Jülich): ExaFLASH, 29 PB of flash on IBM Storage Scale, aiming at "more than 2 TB/s write and 3TB/s read" (Jülich's JUPITER technical page, fz-juelich.de/en/jsc/jupiter/tech), beside the disks of ExaSTORE. Its filesystem page offers `$FSCRATCH`, "the compute project's fast scratch directory inside GPFS", deleted after 30 days; the page does not say which hardware holds it.
- **Leonardo** (CINECA): the DCGP nodes have "local SSD disks ... (3 TB of capacity)"; a job asks for space with `--gres=tmpfs:XX`, gets a private `/tmp` (`TMPDIR=/tmp`) that is unmounted "at the end of the job (all data will be lost)", and pays for it from its budget. The GPU booster nodes are "diskless". The shared storage has a "Fast Tier" of 5.7 PiB on SSDs before a "Capacity Tier" of 106 PiB on disks.
- **MPCDF**'s Viper-GPU (Max Planck, Garching) has a Slurm burst buffer (MPCDF calls it SBF, a "storage buffer"): "flash accelerators", volumes "attached individually to individual compute nodes using NVMe over Fabrics (NVMe-oF)", asked for with a `#BB_LUA` line in the job script; "An ephemeral buffer has a lifetime that ends as soon as the job that uses it ends."

MareNostrum 5's pages refused this server and SURF's Snellius page needs a login: neither is described here. The classic burst buffer was Cray's **DataWarp**, SSDs in service nodes of a Cray XC system ("Cray's DataWarp technology provides an intermediate storage capability, sitting between on node memory and the parallel file system", NERSC at CUG 2016); no HPE page about it could be read, so nothing is said of its present state.

Node-local NVMe is the cheapest burst buffer: 840 GB over 512 nodes is 1.64 GB a node, about a second at the 1 735 MiB/s (1.8 GB/s) a laptop's drive managed with fsync below (a laptop, not a compute node). But it dies with its node, which is exactly when you need the checkpoint, so it must be drained, or copied to a partner node, before it counts.
"#,
        )
        .figure(
            fig("bb-drain"),
            "The 70B model's 840 GB checkpoint, written 8 times, every interval you set, into a burst buffer of the capacity you set, which drains to the parallel filesystem at the bandwidth you set. The model's choices: the buffer takes data at 400 GB/s (2.1 s a checkpoint) while it has room; the drain runs whenever the buffer holds data, also during a write, first in first out; when the buffer is full, the job's write can go on only as fast as the drain frees space, and the job waits. The line is the buffer's fill over time; the numbered marks are the checkpoints, red where the job waited.",
        )
        .goal(
            "stall3",
            "Make the job wait for the first time at its third checkpoint.",
            fig("bb-drain"),
            "firststall=3",
            &format!(
                "With 2 TB and a 10-minute interval, a drain of 0.4 GB/s or less: each interval drains only 0.4 × 602 = 241 GB of an 840 GB checkpoint, so about 600 GB stay behind each time. After two checkpoints about 1.2 TB is still in the buffer, and the third does not fit in the 0.8 TB left: the job waits about {} s there, and from the fourth on, with the buffer full, about {} s at every checkpoint. A smaller buffer brings the first wait forward; a bigger one only postpones it.\n\nWhat prevents it is not capacity but bandwidth: the drain must move a checkpoint per interval, the next question.",
                tidy(Drain::of(2.0, 0.4, 10).stalls()[2], 0),
                tidy(Drain::of(2.0, 0.4, 10).stalls().last().copied().unwrap_or(0.0), 0),
            ),
        )
        .hint("Lower the drain bandwidth step by step with 2 TB and 10 minutes.")
        .about(
            "drainbw",
            "In the figure, with checkpoints every 10 minutes, what is the least drain bandwidth, in GB/s, at which every checkpoint finds the buffer empty, whatever its capacity?",
            drain_need,
            0.05,
            "GB/s",
            &format!(
                "About {} GB/s: 840 GB must leave the buffer within one cycle, the 600 s of computing plus the 2.1 s of writing, during which the drain also runs: 840 / 602.1. On the figure's steps, 1.4 GB/s. Below it the buffer gains a little each cycle and, given enough cycles, fills whatever its size.\n\nThe tempting 840 / 2.1 = 400 GB/s is the fast tier's speed: the buffer exists so the slow tier needs only its average, under 0.4% of that. Writing straight to the slow tier at 1.4 GB/s would make δ ten minutes.",
                tidy(drain_need, 3),
            ),
        )
        .with(fig("bb-drain"))
        .hint("A whole checkpoint must drain in one cycle of computing plus writing.")
        .text(
            r#"
**A fast tier in front of a slow one, on a laptop.** On `laptopthree` (Ubuntu 26.04.1, kernel 7.0, Python 3.14.4, its NVMe drive's ext4 root), a Python script held 400 MiB of state, did "steps" of work on it (a SHA-256 over a quarter of it), and checkpointed it, each way five times, the median shown. Each save writes `ckpt.tmp` in 64 MiB `os.write`s and renames it to `ckpt` (lesson 2's recipe); the third row also calls `os.fsync` on the file before the rename and on the directory after it; the last row renames over an existing `ckpt` without fsync. Then a run of 40 steps checkpointed every 10 steps to `/dev/shm` (a tmpfs, in memory) and started a separate process that copied each checkpoint to the NVMe with fsync while the steps went on. Run on 10 December 2026:

```
$ python3 ckpt.py times
one step: median 195 ms over 8
tmpfs /dev/shm           median 0.110 s (3636 MiB/s), runs 0.105 0.106 0.110 0.110 0.111
NVMe, no fsync           median 0.080 s (4999 MiB/s), runs 0.080 0.080 0.080 0.081 0.081
NVMe, fsync + dir        median 0.231 s (1735 MiB/s), runs 0.223 0.230 0.231 0.231 0.233
NVMe, no fsync, over old median 0.226 s (1772 MiB/s), runs 0.222 0.223 0.226 0.226 0.227
$ python3 ckpt.py drain
  drained ckpt-10 in 0.398 s
  drained ckpt-20 in 0.380 s
  drained ckpt-30 in 0.391 s
  drained ckpt-40 in 0.396 s
step 10: checkpoint to tmpfs 0.109 s at 2.05 s, drain started
step 20: checkpoint to tmpfs 0.137 s at 4.18 s, drain started
step 30: checkpoint to tmpfs 0.134 s at 6.28 s, drain started
step 40: checkpoint to tmpfs 0.134 s at 8.39 s, drain started
40 steps in 8.80 s; waited 0.000 s for a drain
step while draining: mean 208 ms (4 steps); without: mean 196 ms (36 steps)
...
```

(Four lines cut at the end: `on disk: ckpt-10 400 MiB` and the same for 20, 30 and 40.)

(The drain lines come first only because the script's own output went through a pipe and was buffered; the children printed theirs at once.)
"#
        )
        .text(&format!(
            r#"
**What it shows, and what not.** A checkpoint to memory took {} s; a durable one, on the NVMe with fsync, {} s. A checkpoint written without fsync took {} s and was durable nowhere: it sat in the page cache, as *Fluent Linux* taught. The fourth row, without fsync but replacing an old file, cost as much as the fsync: my reading, not proven by the run, is ext4's `auto_da_alloc` (lesson 2), which writes out a file's data when a rename replaces another. Why the write to tmpfs was slower than the buffered one to ext4, the run does not say.

Each drain took about 0.39 s and the next checkpoint came 2 s later, so the job never waited for one; the steps that overlapped a drain took 208 ms on average against 196 ms, on four steps only (my reading: the drain shared the laptop's CPUs and memory with them; the run does not show which). This is a stand-in: a laptop's tmpfs and its own NVMe are memory and one drive in one machine, 3 636 MiB/s against 1 735 MiB/s, while a real burst buffer is a tier of many SSDs in front of hundreds of disks, shared by many jobs, with a network in between. It does not show contention from other jobs, a drain slower than the interval, a buffer that fails, or any parallel filesystem.

Then a job that checkpointed durably every 10 steps was killed with `kill -9` once it had printed `step 27`, and restarted:

```
$ bash kill.sh
killed after: step 27; last line: step 27
checkpoint at step 10
checkpoint at step 20
restart: checkpoint holds step 20, 400 MiB
```

Steps 21 to 27 were lost: 7 steps, about {} s of work at 195 ms a step. On average a failure costs half an interval, here 5 steps, which is the τ/(2M) of the waste formula.
"#,
            "0.110",
            "0.231",
            "0.080",
            tidy(7.0 * 0.195, 1),
        ))
        .multi(
            "bufferdies",
            "A job checkpoints every 10 minutes to each node's local NVMe and drains each checkpoint to Lustre in the background, which takes 6 minutes. A node dies 3 minutes after checkpoint 12 reached the local drives, before its drain had finished. Which hold?",
            &[
                "The job restarts from checkpoint 11, the newest one wholly on Lustre",
                "If the drain wrote checkpoint 12 under its final name, a restart that takes the newest file may read a half-written checkpoint",
                "About 13 minutes of computing are lost, not 3",
                "Nothing is lost: NVMe keeps its data without power, so checkpoint 12 survives on the dead node",
                "Slurm's requeue runs the job again on the same nodes, so it can restart from checkpoint 12 on their local drives",
            ],
            &[0, 1, 2],
            "The first three. A checkpoint on node-local storage counts only once it is drained: the dead node's share of checkpoint 12 is gone, so the newest whole checkpoint is 11, and the work since it, 10 minutes before checkpoint 12 and 3 after, is lost: about 13 minutes, plus the checkpoint and restart times. And a drain is a write like any other: copy to a temporary name, fsync, rename (lesson 2), or a restart can find a file of the right name and half the bytes.\n\nThe NVMe may well keep its data, but on a dead node it is out of reach, and sites wipe a job's local space when the job ends (Leonardo's page: \"all data will be lost\"). A requeued job is a new run of the script from its start, wherever the scheduler places it; nothing promises it the same nodes. This is why SCR, below, copies a checkpoint to a partner node or computes parity across nodes before trusting the cache.",
        )
        .hint("Which copy of checkpoint 12 still exists after the node is gone?")
        .text(
            r#"
**Slurm's burst buffers** (26.11 documentation at tag `slurm-26-11-0-1`; there is no burst buffer on the laptops, NOT RUN). Two plugins exist, set by `BurstBufferType` in `slurm.conf`: `burst_buffer/datawarp`, which "provides hooks to Cray's Datawarp APIs", and `burst_buffer/lua`, which calls a site's `burst_buffer.lua`. A job asks for them by directives at the top of its batch script. DataWarp's are `#DW` lines, from the documentation's example:

```
#!/bin/bash
#DW jobdw type=scratch capacity=1GB access_mode=striped,private pfs=/scratch
#DW stage_in type=file source=/tmp/a destination=/ss/file1
#DW stage_out type=file destination=/tmp/b source=/ss/file1
srun application.sh
```

and `#BB` lines create or destroy a persistent buffer (`#BB create_persistent name=alpha capacity=32GB access=striped type=scratch`). The Lua plugin's directive is `#BB_LUA` (or what `Directive=` in `burst_buffer.conf` names), as at MPCDF above. The stages are stage-in while the job is pending, pre-run, stage-out "Once the job has completed or been cancelled", and teardown; and "they do not happen during the job's execution".
"#,
        )
        .choice(
            "stageout",
            "A job uses `#DW stage_out` to copy its checkpoints from the burst buffer to the parallel filesystem. When does Slurm 26.11 run the stage-out?",
            &[
                "After the job has completed, even if it failed, before the burst buffer is torn down",
                "Every time the job writes a checkpoint into the buffer, so the copy overlaps the computation",
                "Only if the job completes successfully; a failed job's buffer is discarded",
                "When the next job of the same user starts",
            ],
            0,
            "After the job ends. The documentation: \"When the job completes (even if it fails), burst buffer stage-out starts\", the job's state is then stage-out, and teardown follows. A job cancelled with `scancel --hurry`, or one that never ran, skips stage-out.\n\nThe tempting second answer is what this lesson's drain does, but Slurm's stages \"do not happen during the job's execution\": draining while the job computes is the buffer system's work, or the program's (the next step's libraries), not the scheduler's. So stage-out saves a run's final state; it does not protect the checkpoints written along the way.",
        )
        .text(&format!(
            r#"
**The program's own fast tier.** PyTorch's Distributed Checkpoint (2.15 documentation) has `torch.distributed.checkpoint.async_save` (defined in `state_dict_saver`), which "first de-stages the state_dict on to the staging storage (defaults to CPU memory), and then calls the save in a separate thread" and returns a future: the host's RAM is the burst buffer, δ shrinks to the copy from GPU to CPU, and the page's example waits on it with `.result()`. That the loop must wait before its next save, or two drains overlap, is my reading; the page does not say what an earlier second save does. (The page also says "This feature is experimental and subject to change", and in one place that `async_save` returns an `AsyncSaveResponse` instead.)

**SCR**, LLNL's Scalable Checkpoint/Restart library (latest release 3.1.0, August 2024), does it in levels: "SCR caches checkpoints in scalable storage, which is faster but less reliable than the parallel file system. It applies a redundancy scheme to the cache such that checkpoints can be recovered after common system failures": a copy on a partner node, XOR or Reed-Solomon parity across nodes (lesson 3's codes), with RAM disk or node-local SSD as the cache, and only some checkpoints flushed to the parallel filesystem. **PLFS** (Bent et al., SC 2009) was an older fix for the N-to-1 pattern of lesson 5: a "virtual parallel log structured file system" that "remaps an application's preferred data layout into one which is optimized for the underlying file system", and "can reduce checkpoint time by an order of magnitude" on PanFS, Lustre and GPFS. **DAOS** 2.8 (lesson 4) is a store built for this load: in its architecture page, "checkpoints and bulk data" go to NVMe.

The same arithmetic sets how fast the slow tier must be. With node-local flash, δ may drop to about a second; then Young's τ for a 70B job on 512 nodes that each fail once a year (M = {} h) is √(2 × 1 × {}) = {} s, and draining 840 GB per {} s needs {} GB/s: a shorter δ makes the checkpoints more frequent, and the drain must keep up with that.
"#,
            tidy(local_m / HOUR, 1),
            tidy(local_m, 0),
            tidy(local_tau, 0),
            tidy(local_tau, 0),
            tidy(big / 1e9 / local_tau, 1),
        ))
        .figure(
            fig("bb-size"),
            "A checkpoint of 12 bytes a parameter (fp32 weights and Adam's two moments, the course's assumption) from the nodes you set, 4 ranks each, through the aggregate bandwidth the job gets, capped by the nodes' links at 12.5 GB/s each (the model's choice). Nodes fail independently with the mean time you pick, so the job's M is that over the node count. The interval is Daly's; the waste is the expected one of the first figure's model, with a restart as long as δ.",
        )
        .goal(
            "sizegoal",
            "For the 70B model on 512 nodes that each fail once a year, find the smallest aggregate bandwidth that keeps the waste under 2%.",
            fig("bb-size"),
            "params=70&nodes=512&mtbf=1&smallest_under=2",
            &format!(
                "{} GB/s. The job's M is 8 760 / 512 = {} h; at {} GB/s, δ = 840 / {} = {} s, Daly's τ is {} minutes, and the waste {}%. At 5 GB/s less it is just over 2%.\n\nTry 1 024 nodes: M halves and the bandwidth needed doubles, to {} GB/s; at 256 nodes it is {} GB/s. To first order the waste is √(2δ/M); M falls as 1/N while δ stays the same, so to hold δ/M the bandwidth must grow in proportion to the nodes. (The nodes' links, nodes × 12.5 GB/s, cap the bandwidth in the figure only with 16 nodes above 200 GB/s.) LUMI-P's 240 GB/s is a whole filesystem shared by all its users; the fast tiers of the last steps are how a site gives a big job tens of GB/s of its own.",
                size_goal,
                tidy(YEAR_H / 512.0, 1),
                size_goal,
                size_goal,
                tidy(big / 1e9 / f64::from(size_goal), 1),
                tidy(Size::state(2, 512, size_goal, 0).1 / 60.0, 1),
                tidy(Size::state(2, 512, size_goal, 0).2 * 100.0, 2),
                Size::smallest_bw(2, 1024, 0),
                Size::smallest_bw(2, 256, 0),
            ),
        )
        .hint("Pick 70B, 512 nodes and 1 year, then raise the bandwidth 5 GB/s at a time.")
        .text(
            "**What you can do now**

- Compute a checkpoint's size from parameters and bytes per parameter, and its time from the bandwidth a job really gets, limited by its slowest target.
- Compute a job's MTBF from its nodes', and say what independence assumes.
- Size the interval by Young's √(2δM) and Daly's higher-order estimate, say where they part, and estimate the waste.
- Say when a burst buffer helps: a drain of at least a checkpoint per interval, and a checkpoint that counts only once drained.
- Name the fast tiers of LUMI, JUPITER, Leonardo and MPCDF, write Slurm's `#DW` and `#BB_LUA` directives, and say what `async_save`, SCR, PLFS and DAOS each do about checkpoints.

Not run in this lesson: Slurm's burst buffer plugins, DataWarp, PyTorch, SCR, PLFS and DAOS. The checkpoints to tmpfs and NVMe, the drain and the kill were run on laptopthree.

Next: measuring all this without fooling yourself.",
        )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// `value` rounded to `places`, without trailing zeros.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn tidy(value: f64, places: usize) -> String {
    let scale = 10_f64.powi(places as i32);
    let value = (value * scale).round() / scale;
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    // Thousands apart by a plain space in the whole part.
    let (whole, frac) = match text.split_once('.') {
        Some((w, f)) => (w.to_owned(), Some(f.to_owned())),
        None => (text.clone(), None),
    };
    let (sign, digits) = match whole.strip_prefix('-') {
        Some(d) => ("-", d.to_owned()),
        None => ("", whole),
    };
    let mut out = String::from(sign);
    if digits.len() > 4 {
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(' ');
            }
            out.push(c);
        }
    } else {
        out.push_str(&digits);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(&f);
    }
    out
}

/// A whole count for a drawing or a readout.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn shown(value: f64) -> String {
    grouped(value.max(0.0).round() as u128)
}

// The interval against the waste: bb-interval.

/// Seconds of work in the seeded run: 7 days.
const WORK: f64 = 7.0 * DAY;
/// The run gives up after this many failures.
const MAX_FAILURES: usize = 20_000;
const MAX_DELTA: u32 = 3600;
const MAX_MTBF: u32 = 48;
const MAX_TAU: u32 = 720;

/// Where a seeded run's time went.
#[derive(Clone, Debug, Default, PartialEq)]
struct Sim {
    useful: f64,
    checkpoints: f64,
    lost: f64,
    restarts: f64,
    failures: Vec<f64>,
    finished: bool,
}

impl Sim {
    fn wall(&self) -> f64 {
        self.useful + self.checkpoints + self.lost + self.restarts
    }

    fn waste(&self) -> f64 {
        1.0 - self.useful / self.wall().max(1e-9)
    }
}

/// splitmix64: the next number of a fixed sequence.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// An exponential draw with mean `mean`.
#[allow(clippy::cast_precision_loss)]
fn exponential(state: &mut u64, mean: f64) -> f64 {
    let u = ((next(state) >> 11) as f64 + 0.5) / (1_u64 << 53) as f64;
    -mean * u.ln()
}

/// A run of `WORK` seconds of work, checkpointed every `tau` seconds of
/// it in `delta`, restarted in `delta` after each failure; failures
/// exponential with mean `m`, at any time.
fn simulate(delta: f64, m: f64, tau: f64, seed: u64) -> Sim {
    let mut s = Sim::default();
    let mut rng = seed;
    let mut t = 0.0;
    let mut fail = exponential(&mut rng, m);
    let mut left = WORK;
    let mut restarting = false;
    while left > 1e-6 {
        if s.failures.len() >= MAX_FAILURES {
            return s;
        }
        let need = if restarting {
            delta
        } else {
            tau.min(left) + delta
        };
        if t + need <= fail {
            t += need;
            if restarting {
                s.restarts += need;
                restarting = false;
            } else {
                let c = tau.min(left);
                s.useful += c;
                s.checkpoints += delta;
                left -= c;
            }
        } else {
            if restarting {
                s.restarts += fail - t;
            } else {
                s.lost += fail - t;
            }
            t = fail;
            s.failures.push(t);
            fail = t + exponential(&mut rng, m);
            restarting = true;
        }
    }
    s.finished = true;
    s
}

/// A run's checkpoint interval against its waste.
#[derive(Clone, Debug)]
pub struct Interval {
    /// Seconds a checkpoint takes.
    delta: u32,
    /// The job's MTBF, hours.
    mtbf: u32,
    /// Minutes of work between checkpoints.
    tau: u32,
    seed: u64,
    sim: Sim,
}

impl Interval {
    pub fn new(spec: &FigureSpec) -> Self {
        Self::of(
            stop(spec.number("delta", 60.0) / 10.0, 1, MAX_DELTA / 10) * 10,
            stop(spec.number("mtbf", 24.0), 1, MAX_MTBF),
            stop(spec.number("tau", 120.0), 1, MAX_TAU),
        )
    }

    fn of(delta: u32, mtbf: u32, tau: u32) -> Self {
        let mut f = Self {
            delta,
            mtbf,
            tau,
            seed: 1,
            sim: Sim::default(),
        };
        f.rerun();
        f
    }

    fn rerun(&mut self) {
        self.sim = simulate(self.d(), self.m(), self.t(), self.seed);
    }

    fn d(&self) -> f64 {
        f64::from(self.delta)
    }

    fn m(&self) -> f64 {
        f64::from(self.mtbf) * HOUR
    }

    fn t(&self) -> f64 {
        f64::from(self.tau) * 60.0
    }

    /// The expected waste at the interval set.
    fn expected(&self) -> f64 {
        waste(self.t(), self.d(), self.m(), self.d())
    }

    fn best(&self) -> f64 {
        optimum(self.d(), self.m())
    }

    fn min_waste(&self) -> f64 {
        waste(self.best(), self.d(), self.m(), self.d())
    }

    fn near_opt(&self) -> bool {
        (self.t() - self.best()).abs() <= 0.05 * self.best()
    }

    /// The smallest δ on the slider's steps whose best waste is over
    /// `share`, at `mtbf` hours.
    fn smallest_delta_over(share: f64, mtbf: u32) -> u32 {
        let m = f64::from(mtbf) * HOUR;
        (1..=MAX_DELTA / 10)
            .map(|k| k * 10)
            .find(|&d| {
                let d = f64::from(d);
                waste(optimum(d, m), d, m, d) > share
            })
            .unwrap_or(MAX_DELTA)
    }

    /// x of an interval in seconds, on the log scale from 1 to 720 minutes.
    fn x_of(tau: f64) -> f64 {
        let minutes = (tau / 60.0).clamp(1.0, f64::from(MAX_TAU));
        40.0 + minutes.ln() / f64::from(MAX_TAU).ln() * 352.0
    }

    /// The top of the waste axis: the smallest of a few that shows the
    /// curve's bottom with room.
    fn y_top(&self) -> f64 {
        let low = self.min_waste();
        [0.05, 0.1, 0.2, 0.5, 1.0]
            .into_iter()
            .find(|&top| top >= 3.0 * low)
            .unwrap_or(1.0)
    }
}

/// The y of a waste on an axis from 0 at 150 to `top` at 30.
fn y_of(w: f64, top: f64) -> f64 {
    150.0 - (w / top).clamp(0.0, 1.0) * 120.0
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Interval {
    fn size(&self) -> (u32, u32) {
        (400, 316)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (d, m) = (self.d(), self.m());
        let top = self.y_top();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "Expected waste against τ: δ = {} s, M = {} h",
                self.delta, self.mtbf
            ),
        );
        // Axes.
        svg.line((40.0, 150.0), (392.0, 150.0), "lf-line");
        svg.line((40.0, 30.0), (40.0, 150.0), "lf-line");
        svg.text(
            (36.0, 34.0),
            "lf-end lf-tiny lf-muted",
            &format!("{}%", tidy(top * 100.0, 0)),
        );
        svg.text((36.0, 153.0), "lf-end lf-tiny lf-muted", "0%");
        for (minutes, label) in [(1.0, "1 min"), (10.0, "10"), (60.0, "1 h"), (720.0, "12 h")] {
            let x = Self::x_of(minutes * 60.0);
            svg.line((x, 150.0), (x, 154.0), "lf-line");
            let class = if minutes >= 720.0 {
                "lf-end lf-tiny lf-muted"
            } else {
                "lf-mid lf-tiny lf-muted"
            };
            svg.text((x.max(52.0), 165.0), class, label);
        }
        // The curve.
        let mut path = String::new();
        for i in 0..=120 {
            let minutes = (f64::from(MAX_TAU).ln() * f64::from(i) / 120.0).exp();
            let tau = minutes * 60.0;
            let (x, y) = (Self::x_of(tau), y_of(waste(tau, d, m, d), top));
            let _ = write!(path, "{}{x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
        }
        svg.path(&path, "lf-none lf-line");
        let yx = Self::x_of(young(d, m));
        svg.line((yx, 30.0), (yx, 150.0), "lf-line lf-dash lf-thin");
        let best = self.best();
        svg.circle(
            (Self::x_of(best), y_of(self.min_waste(), top)),
            4.0,
            "lf-fill-good",
        );
        let tx = Self::x_of(self.t());
        svg.line((tx, 30.0), (tx, 150.0), "lf-accent-line");
        svg.circle((tx, y_of(self.expected(), top)), 3.0, "lf-fill-accent");
        svg.text(
            (8.0, 182.0),
            "lf-tiny lf-muted",
            &format!(
                "Dashed: Young {} min. Dot: best {} min. Line: your {} min.",
                tidy(young(d, m) / 60.0, 1),
                tidy(best / 60.0, 1),
                self.tau
            ),
        );
        // The seeded run.
        let s = &self.sim;
        let wall = s.wall().max(1.0);
        svg.text(
            (8.0, 202.0),
            "lf-small",
            &if s.finished {
                format!(
                    "One run of 7 days' work: {} failures, {} days",
                    shown(s.failures.len() as f64),
                    tidy(wall / DAY, 1)
                )
            } else {
                format!(
                    "One run: still unfinished after {} failures",
                    shown(MAX_FAILURES as f64)
                )
            },
        );
        svg.rect((8.0, 210.0, 384.0, 16.0), 2.0, "lf-box");
        for &f in s.failures.iter().take(400) {
            let x = 8.0 + f / wall * 384.0;
            svg.line((x, 210.0), (x, 226.0), "lf-bad-line");
        }
        let parts = [
            (s.useful, "lf-fill-good", "work"),
            (s.checkpoints, "lf-fill-accent", "checkpoints"),
            (s.lost, "lf-fill-bad", "lost"),
            (s.restarts, "lf-fill-warn", "restarts"),
        ];
        let mut x = 8.0;
        for (part, class, _) in parts {
            let w = part / wall * 384.0;
            if w > 0.0 {
                svg.rect((x, 234.0, w.max(0.5), 16.0), 0.0, class);
            }
            x += w;
        }
        let shares = parts
            .iter()
            .map(|(part, _, name)| format!("{name} {}%", tidy(part / wall * 100.0, 1)))
            .collect::<Vec<_>>();
        svg.text((8.0, 266.0), "lf-tiny", &shares[..2].join(", "));
        svg.text((8.0, 280.0), "lf-tiny", &shares[2..].join(", "));
        svg.text(
            (8.0, 302.0),
            "lf-small",
            &format!(
                "Waste: expected {}%, this run {}%",
                tidy(self.expected() * 100.0, 2),
                tidy(s.waste() * 100.0, 2)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "delta",
                "Checkpoint time δ",
                (10.0, f64::from(MAX_DELTA), 10.0),
                self.d(),
                format!("{} s", self.delta),
            ),
            slider(
                "mtbf",
                "Job MTBF M",
                (1.0, f64::from(MAX_MTBF), 1.0),
                f64::from(self.mtbf),
                format!("{} h", self.mtbf),
            ),
            slider(
                "tau",
                "Interval τ",
                (1.0, f64::from(MAX_TAU), 1.0),
                f64::from(self.tau),
                format!("{} min", self.tau),
            ),
            button("seed", "New failures", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("delta") {
            self.delta = stop(v / 10.0, 1, MAX_DELTA / 10) * 10;
        }
        if let Some(v) = action.set("mtbf") {
            self.mtbf = stop(v, 1, MAX_MTBF);
        }
        if let Some(v) = action.set("tau") {
            self.tau = stop(v, 1, MAX_TAU);
        }
        if action.pressed() == Some("seed") {
            self.seed += 1;
        }
        if !matches!(action, Action::Tick) {
            self.rerun();
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn readout(&self) -> String {
        let (d, m) = (self.d(), self.m());
        format!(
            "With δ = {} s and M = {} h, a checkpoint every {} minutes wastes {}% of the run on average; the best interval, {} minutes, wastes {}% (Young's rule gives {} minutes, Daly's {}); this seeded run had {} and wasted {}%.",
            self.delta,
            self.mtbf,
            self.tau,
            tidy(self.expected() * 100.0, 2),
            tidy(self.best() / 60.0, 1),
            tidy(self.min_waste() * 100.0, 2),
            tidy(young(d, m) / 60.0, 1),
            tidy(daly(d, m) / 60.0, 1),
            if self.sim.failures.len() == 1 {
                "1 failure".to_owned()
            } else {
                format!("{} failures", shown(self.sim.failures.len() as f64))
            },
            tidy(self.sim.waste() * 100.0, 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "delta" => is(want, self.d()),
            "mtbf" => is(want, f64::from(self.mtbf)),
            "nearopt" => flag(want, self.near_opt()),
            "minwaste_over" => want
                .parse::<f64>()
                .is_ok_and(|v| self.min_waste() * 100.0 > v),
            _ => false,
        })
    }
}

// A burst buffer filling and draining: bb-drain.

/// GB of the checkpoint: the 70B model.
const CKPT_GB: f64 = 840.0;
/// GB/s the buffer takes data at while it has room.
const FAST: f64 = 400.0;
const CKPTS: usize = 8;

/// One checkpoint into the buffer and the interval after it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cycle {
    /// Seconds from the run's start when the checkpoint begins.
    at: f64,
    /// GB in the buffer when it begins.
    before: f64,
    /// Seconds the write took.
    write: f64,
    /// Seconds of that the job waited for room.
    stall: f64,
    /// Seconds, after the write began, at which the buffer became full.
    full_at: Option<f64>,
    /// GB in the buffer when the write ended.
    after: f64,
}

/// A burst buffer in front of the parallel filesystem.
#[derive(Clone, Debug)]
pub struct Drain {
    /// Capacity, in halves of a TB.
    cap: u32,
    /// Drain bandwidth, in tenths of a GB/s.
    drain: u32,
    /// Minutes of computing between checkpoints.
    interval: u32,
}

impl Drain {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            cap: stop(spec.number("cap", 2.0) * 2.0, 2, 10),
            drain: stop(spec.number("drain", 1.0) * 10.0, 1, 50),
            interval: stop(spec.number("interval", 10.0), 2, 60),
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn of(cap_tb: f64, drain: f64, interval: u32) -> Self {
        Self {
            cap: (cap_tb * 2.0).round() as u32,
            drain: (drain * 10.0).round() as u32,
            interval,
        }
    }

    fn capacity(&self) -> f64 {
        f64::from(self.cap) * 500.0
    }

    fn rate(&self) -> f64 {
        f64::from(self.drain) / 10.0
    }

    fn tau(&self) -> f64 {
        f64::from(self.interval) * 60.0
    }

    /// The least drain that empties the buffer within each cycle.
    fn sustained(interval: u32) -> f64 {
        CKPT_GB / (f64::from(interval) * 60.0 + CKPT_GB / FAST)
    }

    fn cycles(&self) -> Vec<Cycle> {
        let (c, d, tau) = (self.capacity(), self.rate(), self.tau());
        let mut out = Vec::with_capacity(CKPTS);
        let (mut t, mut b) = (0.0, 0.0);
        for _ in 0..CKPTS {
            let free = c - b;
            // Filling at FAST − d until full, then at the drain's pace.
            let fits = CKPT_GB * (1.0 - d / FAST) <= free + 1e-9;
            let (write, full_at, after) = if fits {
                let w = CKPT_GB / FAST;
                (w, None, b + CKPT_GB - d * w)
            } else {
                let t1 = free / (FAST - d);
                let rest = CKPT_GB - FAST * t1;
                (t1 + rest / d, Some(t1), c)
            };
            out.push(Cycle {
                at: t,
                before: b,
                write,
                stall: write - CKPT_GB / FAST,
                full_at,
                after,
            });
            t += write + tau;
            b = (after - d * tau).max(0.0);
        }
        out
    }

    fn stalls(&self) -> Vec<f64> {
        self.cycles().iter().map(|c| c.stall).collect()
    }

    /// The first checkpoint (from 1) at which the job waited.
    fn first_stall(&self) -> Option<usize> {
        self.stalls().iter().position(|&s| s > 1e-6).map(|i| i + 1)
    }

    /// Whether every checkpoint found the buffer empty.
    fn all_empty(&self) -> bool {
        self.cycles().iter().all(|c| c.before < 1e-6)
    }

    /// GB still only in the buffer when the run's last write ends.
    fn undrained(&self) -> f64 {
        self.cycles().last().map_or(0.0, |c| c.after)
    }

    /// Checkpoints wholly on the parallel filesystem when the last write
    /// ends: first in, first out.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn safe(&self) -> usize {
        let written = CKPT_GB * CKPTS as f64;
        let drained = written - self.undrained();
        ((drained + 1e-6) / CKPT_GB).floor() as usize
    }

    fn total(&self) -> f64 {
        self.cycles()
            .last()
            .map_or(1.0, |c| c.at + c.write + self.tau())
    }
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Drain {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (c, d, tau) = (self.capacity(), self.rate(), self.tau());
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "840 GB every {} min into {} TB, drained at {} GB/s",
                self.interval,
                tidy(c / 1000.0, 1),
                tidy(d, 1)
            ),
        );
        let total = self.total();
        let x_of = |t: f64| 40.0 + t / total * 352.0;
        let y_of = |gb: f64| 170.0 - gb / c * 130.0;
        svg.line((40.0, 170.0), (392.0, 170.0), "lf-line");
        svg.line((40.0, 40.0), (40.0, 170.0), "lf-line");
        svg.line((40.0, 40.0), (392.0, 40.0), "lf-bad-line lf-dash lf-thin");
        svg.text((36.0, 44.0), "lf-end lf-tiny lf-muted", "full");
        svg.text((36.0, 173.0), "lf-end lf-tiny lf-muted", "0");
        let mut path = format!("M{:.1} {:.1}", x_of(0.0), y_of(0.0));
        for cy in self.cycles() {
            let mut pt = |t: f64, gb: f64| {
                let _ = write!(path, " L{:.1} {:.1}", x_of(t), y_of(gb));
            };
            pt(cy.at, cy.before);
            if let Some(t1) = cy.full_at {
                pt(cy.at + t1, c);
            }
            pt(cy.at + cy.write, cy.after);
            let end = cy.at + cy.write;
            let empty_at = cy.after / d;
            if empty_at < tau {
                pt(end + empty_at, 0.0);
                pt(end + tau, 0.0);
            } else {
                pt(end + tau, cy.after - d * tau);
            }
        }
        svg.path(&path, "lf-none lf-accent-line");
        for (i, cy) in self.cycles().iter().enumerate() {
            let x = x_of(cy.at);
            let waited = cy.stall > 1e-6;
            svg.rect(
                (x - 7.0, 176.0, 14.0, 14.0),
                2.0,
                if waited { "lf-fill-bad" } else { "lf-box" },
            );
            svg.text((x, 187.0), "lf-mid lf-tiny", &(i + 1).to_string());
        }
        let waits: Vec<String> = self
            .cycles()
            .iter()
            .enumerate()
            .filter(|(_, cy)| cy.stall > 1e-6)
            .map(|(i, _)| (i + 1).to_string())
            .collect();
        let stall: f64 = self.stalls().iter().sum();
        svg.text(
            (8.0, 212.0),
            "lf-small",
            &if waits.is_empty() {
                "The job never waited: each checkpoint took 2.1 s".to_owned()
            } else {
                format!(
                    "Waited at checkpoint {}: {} s in all",
                    waits.join(", "),
                    shown(stall)
                )
            },
        );
        svg.text(
            (8.0, 232.0),
            "lf-small",
            &format!(
                "Empty before each checkpoint at {} GB/s or more",
                tidy(Self::sustained(self.interval), 2)
            ),
        );
        svg.text(
            (8.0, 252.0),
            "lf-small",
            &format!(
                "After the 8th write: {} GB only in the buffer",
                shown(self.undrained())
            ),
        );
        svg.text(
            (8.0, 272.0),
            "lf-small",
            &format!(
                "Wholly on the parallel filesystem: checkpoints 1 to {}",
                self.safe()
            ),
        );
        svg.text(
            (8.0, 292.0),
            "lf-tiny lf-muted",
            "Squares: checkpoints, red where the job waited",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cap",
                "Buffer capacity",
                (1.0, 5.0, 0.5),
                self.capacity() / 1000.0,
                format!("{} TB", tidy(self.capacity() / 1000.0, 1)),
            ),
            slider(
                "drain",
                "Drain bandwidth",
                (0.1, 5.0, 0.1),
                self.rate(),
                format!("{} GB/s", tidy(self.rate(), 1)),
            ),
            slider(
                "interval",
                "Interval",
                (2.0, 60.0, 1.0),
                f64::from(self.interval),
                format!("{} min", self.interval),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("cap") {
            self.cap = stop(v * 2.0, 2, 10);
        }
        if let Some(v) = action.set("drain") {
            self.drain = stop(v * 10.0, 1, 50);
        }
        if let Some(v) = action.set("interval") {
            self.interval = stop(v, 2, 60);
        }
    }

    fn readout(&self) -> String {
        let stall: f64 = self.stalls().iter().sum();
        let waited = match self.first_stall() {
            None => "the job never waits".to_owned(),
            Some(k) => format!(
                "the job first waits at checkpoint {k} and waits {} s in all",
                shown(stall)
            ),
        };
        format!(
            "With 840 GB every {} minutes into a {} TB buffer drained at {} GB/s, {}; {} GB/s would empty the buffer before every checkpoint, and after the 8th write {} GB are still only in the buffer.",
            self.interval,
            tidy(self.capacity() / 1000.0, 1),
            tidy(self.rate(), 1),
            waited,
            tidy(Self::sustained(self.interval), 2),
            shown(self.undrained()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "firststall" => want
                .parse::<usize>()
                .is_ok_and(|k| self.first_stall() == Some(k)),
            "allempty" => flag(want, self.all_empty()),
            "interval" => is(want, f64::from(self.interval)),
            _ => false,
        })
    }
}

// A checkpoint's size, time and waste: bb-size.

/// Billions of parameters of the models offered.
const MODELS: [f64; 4] = [1.3, 7.0, 70.0, 400.0];
const MODEL_NAMES: [&str; 4] = ["1.3B", "7B", "70B", "400B"];
/// A node's MTBF, years.
const NODE_YEARS: [f64; 3] = [1.0, 3.0, 5.0];
const MAX_BW: u32 = 400;

/// A model, a node count and the bandwidth the job gets.
#[derive(Clone, Debug)]
pub struct Size {
    model: usize,
    /// Nodes are 2 to this power.
    nodes: u32,
    /// GB/s of the job's share of the filesystem.
    bw: u32,
    years: usize,
}

impl Size {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            model: stop(spec.number("model", 2.0), 0, 3) as usize,
            nodes: stop(spec.number("nodes", 9.0), 4, 10),
            bw: stop(spec.number("bw", 20.0) / 5.0, 1, MAX_BW / 5) * 5,
            years: stop(spec.number("years", 0.0), 0, 2) as usize,
        }
    }

    /// (δ in s, Daly's τ in s, waste) for a model, nodes, bandwidth and
    /// node MTBF.
    fn state(model: usize, nodes: u32, bw: u32, years: usize) -> (f64, f64, f64) {
        let size = MODELS[model] * BYTES_PER_PARAM;
        let n = f64::from(nodes);
        let rate = f64::from(bw).min(n * LINK);
        let delta = size / rate;
        let m = job_mtbf(NODE_YEARS[years] * YEAR_H, n) * HOUR;
        let tau = daly(delta, m);
        (delta, tau, waste(tau, delta, m, delta))
    }

    /// The smallest bandwidth on the slider's steps with waste under 2%.
    fn smallest_bw(model: usize, nodes: u32, years: usize) -> u32 {
        (1..=MAX_BW / 5)
            .map(|k| k * 5)
            .find(|&bw| Self::state(model, nodes, bw, years).2 < 0.02)
            .unwrap_or(MAX_BW)
    }

    fn n(&self) -> u32 {
        1 << self.nodes
    }

    fn now(&self) -> (f64, f64, f64) {
        Self::state(self.model, self.n(), self.bw, self.years)
    }

    fn smallest_under(&self, pct: f64) -> bool {
        let under = |bw: u32| Self::state(self.model, self.n(), bw, self.years).2 * 100.0 < pct;
        under(self.bw) && (self.bw <= 5 || !under(self.bw - 5))
    }

    fn m_hours(&self) -> f64 {
        NODE_YEARS[self.years] * YEAR_H / f64::from(self.n())
    }
}

impl Figure for Size {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let gb = MODELS[self.model] * BYTES_PER_PARAM;
        let n = self.n();
        let (delta, tau, w) = self.now();
        let links = f64::from(n) * LINK;
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "{} × 12 bytes = {} GB from {} nodes",
                MODEL_NAMES[self.model],
                tidy(gb, 1),
                shown(f64::from(n))
            ),
        );
        svg.text(
            (8.0, 35.0),
            "lf-small",
            &format!(
                "{} ranks, {} MB each",
                shown(f64::from(n) * 4.0),
                tidy(gb * 1000.0 / (f64::from(n) * 4.0), 1)
            ),
        );
        // Bandwidth: the share against the nodes' links, on a 0 to 400 scale.
        svg.text((8.0, 58.0), "lf-small", "Bandwidth, GB/s (scale to 400)");
        svg.rect((8.0, 64.0, 384.0, 14.0), 2.0, "lf-box");
        let used = f64::from(self.bw).min(links);
        svg.rect(
            (8.0, 64.0, (used / 400.0 * 384.0).max(1.5), 14.0),
            2.0,
            "lf-fill-accent",
        );
        svg.text(
            (8.0, 94.0),
            "lf-tiny",
            &if f64::from(self.bw) > links {
                format!("Links cap it: {} × 12.5 = {} GB/s", n, tidy(links, 1))
            } else {
                format!(
                    "Share {} GB/s; links could take {} GB/s",
                    self.bw,
                    tidy(links, 1)
                )
            },
        );
        svg.text(
            (8.0, 118.0),
            "lf-small",
            &format!(
                "δ = {} s; M = {} h; Daly's τ = {} min",
                tidy(delta, 1),
                tidy(self.m_hours(), 1),
                tidy(tau / 60.0, 1)
            ),
        );
        // Waste on a 0 to 10% scale with the 2% mark.
        svg.text((8.0, 144.0), "lf-small", "Waste at Daly's τ (scale to 10%)");
        svg.rect((8.0, 150.0, 384.0, 14.0), 2.0, "lf-box");
        svg.rect(
            (8.0, 150.0, (w / 0.1).min(1.0) * 384.0 + 0.5, 14.0),
            2.0,
            if w < 0.02 {
                "lf-fill-good"
            } else {
                "lf-fill-bad"
            },
        );
        let two = 8.0 + 0.2 * 384.0;
        svg.line((two, 146.0), (two, 168.0), "lf-line lf-dash");
        svg.text((two, 180.0), "lf-mid lf-tiny lf-muted", "2%");
        svg.text(
            (8.0, 204.0),
            "lf-small",
            &format!(
                "Waste {}%, first order √(2δ/M) {}%",
                tidy(w * 100.0, 2),
                tidy((2.0 * delta / (self.m_hours() * HOUR)).sqrt() * 100.0, 2)
            ),
        );
        svg.text(
            (8.0, 228.0),
            "lf-small lf-muted",
            &format!(
                "Under 2% from {} GB/s",
                Self::smallest_bw(self.model, n, self.years)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("model", "Model", &MODEL_NAMES, self.model),
            slider(
                "nodes",
                "Nodes",
                (4.0, 10.0, 1.0),
                f64::from(self.nodes),
                self.n().to_string(),
            ),
            slider(
                "bw",
                "Job's bandwidth",
                (5.0, f64::from(MAX_BW), 5.0),
                f64::from(self.bw),
                format!("{} GB/s", self.bw),
            ),
            pick(
                "years",
                "Node MTBF",
                &["1 year", "3 years", "5 years"],
                self.years,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("model") {
            self.model = i.min(3);
        }
        if let Some(v) = action.set("nodes") {
            self.nodes = stop(v, 4, 10);
        }
        if let Some(v) = action.set("bw") {
            self.bw = stop(v / 5.0, 1, MAX_BW / 5) * 5;
        }
        if let Some(i) = action.picked("years") {
            self.years = i.min(2);
        }
    }

    fn readout(&self) -> String {
        let (delta, tau, w) = self.now();
        format!(
            "A {} model's {} GB checkpoint from {} nodes at {} GB/s takes {} s; with nodes failing once in {} the job's MTBF is {} h, Daly's interval {} minutes and the waste {}%, under 2% from {} GB/s.",
            MODEL_NAMES[self.model],
            tidy(MODELS[self.model] * BYTES_PER_PARAM, 1),
            self.n(),
            tidy(f64::from(self.bw).min(f64::from(self.n()) * LINK), 1),
            tidy(delta, 1),
            ["a year", "3 years", "5 years"][self.years],
            tidy(self.m_hours(), 1),
            tidy(tau / 60.0, 1),
            tidy(w * 100.0, 2),
            Self::smallest_bw(self.model, self.n(), self.years),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "params" => is(want, MODELS[self.model]),
            "nodes" => is(want, f64::from(self.n())),
            "mtbf" => is(want, NODE_YEARS[self.years]),
            "smallest_under" => want.parse::<f64>().is_ok_and(|p| self.smallest_under(p)),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn the_text_numbers() {
        assert!(close(1.3e9 * 12.0, 15.6e9, 1.0));
        assert!(close(15.6e9 / 64.0, 243.75e6, 1.0));
        assert!(close(840e9 / 240e9, 3.5, 1e-12));
        // The busy OST: 26.25 GB at 1.875 GB/s.
        assert!(close(840e9 / 32.0 / 1.875e9, 14.0, 1e-9));
        assert!(close(840e9 / 32.0 / 7.5e9, 3.5, 1e-9));
        assert!(close(840.0 / (31.0 * 7.5 + 1.875), 3.58, 0.005));
        // Young and Daly at δ = 60 s, M = 24 h.
        assert!(close(young(60.0, DAY), 3219.94, 0.01));
        assert!(close(daly(60.0, DAY), 3180.06, 0.01));
        assert!(close(
            first_order(young(60.0, DAY), 60.0, DAY),
            0.037_27,
            1e-5
        ));
        assert!(close(
            waste(optimum(60.0, DAY), 60.0, DAY, 60.0),
            0.037_47,
            1e-5
        ));
        // Daly's formula sits on the model's exact optimum here.
        assert!(close(daly(60.0, DAY), optimum(60.0, DAY), 0.01));
        // The question: δ = 5 min, M = 12 h.
        assert!(close(young(300.0, 12.0 * HOUR), 5091.17, 0.01));
        assert!(close(daly(300.0, 12.0 * HOUR), 4893.1, 0.1));
        assert!(close((300.0_f64 * 43_200.0).sqrt(), 3600.0, 1e-9));
        assert!(close((2.0_f64 * 5.0 * 43_200.0).sqrt(), 657.3, 0.05));
        // A job on 1 000 nodes that each fail once in 5 years.
        assert!(close(job_mtbf(5.0 * YEAR_H, 1000.0), 43.8, 1e-9));
        // The laptop: 7 steps lost, 195 ms each.
        assert_eq!(tidy(7.0 * 0.195, 1), "1.4");
        // LUMI-F against LUMI-P.
        assert!(close(1740.0 / 240.0, 7.25, 1e-12));
        // Node-local: 840 GB over 512 nodes; δ = 1 s, M from a year a node.
        assert!(close(840.0 / 512.0, 1.64, 0.005));
        let m = job_mtbf(YEAR_H, 512.0) * HOUR;
        assert!(close(m / HOUR, 17.1, 0.05));
        let t = young(1.0, m);
        assert!(close(t, 351.0, 0.5));
        assert!(close(840.0 / t, 2.4, 0.05));
        // The drain needed every 10 minutes.
        assert!(close(Drain::sustained(10), 1.3951, 1e-4));
        assert!(close(400.0 / Drain::sustained(10), 286.7, 0.1));
        assert_eq!(tidy(12_345.6, 0), "12 346");
        assert_eq!(tidy(3219.94, 0), "3220");
    }

    #[test]
    fn young_and_daly_part_where_delta_nears_m() {
        let m = DAY;
        // δ ≪ M: all three within 1.3%.
        let (y, d, o) = (young(60.0, m), daly(60.0, m), optimum(60.0, m));
        assert!((y - o).abs() / o < 0.013 && (d - o).abs() / o < 1e-4);
        // δ = M/2: Young M, Daly 0.69 M, the model 0.70 M.
        let half = m / 2.0;
        assert!(close(young(half, m) / m, 1.0, 1e-9));
        assert!(close(daly(half, m) / m, 0.694, 0.001));
        assert!(close(optimum(half, m) / m, 0.698, 0.001));
        // Past 2M, Daly says M.
        assert!(close(daly(3.0 * m, m), m, 1e-9));
        // The first-order waste is the exact one only for small δ/M.
        let small =
            (first_order(young(60.0, m), 60.0, m) - waste(young(60.0, m), 60.0, m, 0.0)).abs();
        let big =
            (first_order(young(half, m), half, m) - waste(young(half, m), half, m, 0.0)).abs();
        assert!(small < 0.001 && big > 0.1, "{small} {big}");
    }

    #[test]
    fn the_seeded_run_tracks_its_time() {
        let f = Interval::of(60, 24, 53);
        let s = &f.sim;
        assert!(s.finished);
        assert!(close(s.useful, WORK, 1e-6));
        // Every second is work, checkpoint, lost or restart.
        assert!(s.lost > 0.0 && s.restarts > 0.0);
        assert!(s.restarts <= 60.0 * s.failures.len() as f64 + 1e-6);
        // Seeded: the same run again, another after a press.
        assert_eq!(Interval::of(60, 24, 53).sim, f.sim);
        let mut g = f.clone();
        g.act(&Action::Press("seed".to_owned()));
        assert_ne!(g.sim, f.sim);
        // Over many seeds the mean waste is near the expected one.
        let mut sum = 0.0;
        for seed in 1..=200 {
            sum += simulate(60.0, DAY, 53.0 * 60.0, seed).waste();
        }
        let mean = sum / 200.0;
        assert!(close(mean, f.expected(), 0.003), "{mean} {}", f.expected());
    }

    #[test]
    fn nearopt_is_51_to_55_minutes() {
        let goal = "delta=60&mtbf=24&nearopt=1";
        let mut f = Interval::new(&fig("bb-interval"));
        assert!(!f.reached(goal));
        let hits: Vec<u32> = (1..=MAX_TAU)
            .filter(|&t| Interval::of(60, 24, t).reached(goal))
            .collect();
        assert_eq!(hits, vec![51, 52, 53, 54, 55]);
        f.act(&set("tau", 53.0));
        assert!(f.reached(goal));
        assert!(close(f.best() / 60.0, 53.0, 0.05));
        assert!(close(young(60.0, DAY) / 60.0, 53.7, 0.05));
        assert!(f.expected() < Interval::of(60, 24, 120).expected());
        assert!(f.readout().contains("53 minutes"));
        assert!(f.draw().contains("Young 53.7 min"));
    }

    #[test]
    fn waste20_needs_a_long_checkpoint() {
        let goal = "mtbf=24&minwaste_over=20";
        let over = Interval::smallest_delta_over(0.20, 24);
        assert!((1600..=1800).contains(&over), "{over}");
        let mut f = Interval::new(&fig("bb-interval"));
        assert!(!f.reached(goal));
        f.act(&set("delta", f64::from(over - 10)));
        assert!(!f.reached(goal));
        f.act(&set("delta", f64::from(over)));
        assert!(f.reached(goal));
        // The first-order waste there is lower than the model's.
        let (d, m) = (f64::from(over), DAY);
        assert!((2.0 * d / m).sqrt() < waste(optimum(d, m), d, m, d));
        assert!(young(d, m) > daly(d, m));
        // Any δ above it also meets it, and a longer M undoes it.
        f.act(&set("delta", 3600.0));
        assert!(f.reached(goal));
        f.act(&set("mtbf", 48.0));
        assert!(!f.reached(goal));
    }

    #[test]
    fn interval_draws_and_survives_extremes() {
        let mut f = Interval::new(&fig("bb-interval"));
        f.act(&set("delta", 3600.0));
        f.act(&set("mtbf", 1.0));
        f.act(&set("tau", 720.0));
        assert!(!f.sim.finished);
        assert!(f.draw().contains("still unfinished"));
        f.act(&set("tau", 1.0));
        assert!(!f.draw().is_empty() && !f.readout().is_empty());
    }

    #[test]
    fn drain_cycles() {
        // Start: 2 TB, 1 GB/s, 10 min: the first wait at the 6th.
        let f = Drain::new(&fig("bb-drain"));
        assert_eq!(f.first_stall(), Some(6));
        assert!(!f.reached("firststall=3"));
        // 0.4 GB/s: the third.
        let g = Drain::of(2.0, 0.4, 10);
        assert_eq!(g.first_stall(), Some(3));
        let last = g.stalls().last().copied().unwrap_or(0.0);
        assert!(close(last, 1498.0, 1.0), "{last}");
        // The third waits about 94 s; from the fourth on, about 1498 s each.
        let waits = g.stalls();
        assert!(close(waits[2], 93.7, 0.05), "{}", waits[2]);
        assert!(waits[3..].iter().all(|&w| close(w, 1497.9, 0.05)));
        assert!(waits[..2].iter().all(|&w| w.abs() < 1e-9));
        // 0.4 × 602.1 ≈ 241 GB drained a cycle.
        assert!(close(0.4 * (600.0 + 2.1), 240.8, 0.1));
        // 1.4 GB/s: always empty; 1.3: never waits in 8 but not empty.
        assert!(Drain::of(2.0, 1.4, 10).all_empty());
        let h = Drain::of(2.0, 1.3, 10);
        assert!(h.first_stall().is_none() && !h.all_empty());
        // The written bytes balance: the buffer never passes its capacity.
        for cap in 2..=10 {
            for drain in 1..=50 {
                for interval in [2, 10, 60] {
                    let d = Drain {
                        cap,
                        drain,
                        interval,
                    };
                    for cy in d.cycles() {
                        assert!(cy.after <= d.capacity() + 1e-6 && cy.before >= 0.0);
                        assert!(cy.stall >= -1e-9);
                    }
                    assert!(d.safe() <= CKPTS);
                    // all_empty is exactly drain ≥ the sustained rate.
                    assert_eq!(
                        d.all_empty(),
                        d.rate() + 1e-9 >= Drain::sustained(interval),
                        "{cap} {drain} {interval}"
                    );
                }
            }
        }
    }

    #[test]
    fn stall3_states() {
        let goal = "firststall=3";
        let mut f = Drain::new(&fig("bb-drain"));
        f.act(&set("drain", 0.4));
        assert!(f.reached(goal));
        // At 2 TB and 10 minutes, exactly the drains up to 0.4 GB/s.
        for drain in 1..=50 {
            let d = Drain {
                cap: 4,
                drain,
                interval: 10,
            };
            assert_eq!(d.reached(goal), drain <= 4, "{drain}");
        }
        assert!(f.draw().contains("Waited at checkpoint 3, 4"));
        assert!(f.readout().contains("first waits at checkpoint 3"));
        f.act(&set("drain", 1.4));
        assert!(f.draw().contains("never waited"));
        // The 8th was just written: 7 are wholly drained.
        assert!(f.draw().contains("checkpoints 1 to 7"));
    }

    #[test]
    fn size_goal_is_70_gbs() {
        let goal = "params=70&nodes=512&mtbf=1&smallest_under=2";
        let mut f = Size::new(&fig("bb-size"));
        assert!(!f.reached(goal));
        let (_, _, w) = f.now();
        assert!(close(w, 0.0371, 0.0001), "{w}");
        assert_eq!(Size::smallest_bw(2, 512, 0), 70);
        assert_eq!(Size::smallest_bw(2, 1024, 0), 140);
        assert_eq!(Size::smallest_bw(2, 256, 0), 35);
        f.act(&set("bw", 70.0));
        assert!(f.reached(goal));
        f.act(&set("bw", 75.0));
        assert!(!f.reached(goal));
        let (d, t, w) = Size::state(2, 512, 70, 0);
        assert!(close(d, 12.0, 1e-9) && w < 0.02);
        assert!(close(t / 60.0, 20.1, 0.05), "{t}");
        assert!(Size::state(2, 512, 65, 0).2 >= 0.02);
        // Reached by the controls from another start.
        let mut g = Size::new(&fig("bb-size"));
        g.act(&choose("model", 0));
        g.act(&set("nodes", 4.0));
        g.act(&choose("model", 2));
        g.act(&set("nodes", 9.0));
        g.act(&set("bw", 70.0));
        assert!(g.reached(goal));
        assert!(g.draw().contains("Under 2% from 70 GB/s"));
        // Few nodes: the links cap the bandwidth.
        g.act(&set("nodes", 4.0));
        g.act(&set("bw", 400.0));
        assert!(g.draw().contains("Links cap it: 16 × 12.5 = 200 GB/s"));
        // The links bind only at 16 nodes above 200 GB/s.
        for nodes in 4..=10_u32 {
            let links = f64::from(1_u32 << nodes) * LINK;
            assert_eq!(links < f64::from(MAX_BW), nodes == 4, "{nodes}");
        }
    }
}
