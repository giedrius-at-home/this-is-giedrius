//! Lesson 6 of the capstone: the report. Who reads it and so its order,
//! a claim as a number with its conditions, percentiles and intervals,
//! whether a difference is real, graphs that do not mislead, baselines and
//! the COST of a scalable system, limits, what you would change, how to
//! repeat it, and the rubric.
//!
//! Its figures: three latency distributions from fixed sequences whose
//! means look alike and whose tails do not; two variants of a job run n
//! times from fixed sequences, with their rough 95% intervals and whether
//! they stand apart; one pair of measurements drawn on an axis from zero,
//! a cut axis and a logarithmic one; and the report's claims as cards to
//! which measurements are attached as evidence.
//!
//! Read on 9 December 2026: Frank McSherry, Michael Isard and Derek G.
//! Murray, "Scalability! But at what COST?", HotOS 2015 (the abstract on
//! the USENIX page of the paper); Frank McSherry's blog post of the same
//! title, 15 January 2015 (its PageRank table); "Site Reliability
//! Engineering", chapter 4 ("Service Level Objectives"). The rest is from
//! the lessons named in the text.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![report()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "crep-tail" => Box::new(Tail::new(spec)),
        "crep-runs" => Box::new(Runs::new(spec)),
        "crep-axis" => Box::new(Axis::new(spec)),
        "crep-claims" => Box::new(Claims::new(spec)),
        _ => return None,
    })
}

// The example's numbers: the training lesson's night run, and this
// lesson's own choices, all the example's.

/// The averaging job on one laptop with 4 CPUs, in minutes (lesson 3).
const JOB_ONE: f64 = 35.0;
/// The same job on three laptops of 4 CPUs each, in minutes.
const JOB_THREE: f64 = 14.0;
/// One process, one thread, reading the snapshot's files, in minutes.
const JOB_SINGLE: f64 = 12.0;
/// The job after a change that saves 4%, in minutes.
const JOB_AFTER: f64 = 33.6;
/// Five runs of the writer's catch-up test, check-ins a second.
const CATCHUP: [f64; 5] = [152.0, 145.0, 159.0, 148.0, 156.0];
/// The serving lesson's replica: μ a second, and the rate of the question.
const MU: f64 = 50.0;
const LAMBDA: f64 = 30.0;

/// Mean, sample standard deviation and the rough 95% half-width
/// 2 × s ÷ √n of a set of runs.
fn stats(xs: &[f64]) -> (f64, f64, f64) {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
    let s = var.sqrt();
    (mean, s, 2.0 * s / n.sqrt())
}

/// Runs each variant needs before the rough intervals of two variants
/// stop overlapping: 2 × (2 s ÷ √n) < Δ, so n > 16 (s ÷ Δ)².
fn runs_apart(s: f64, delta: f64) -> f64 {
    16.0 * (s / delta).powi(2)
}

/// The same by the measuring lesson's finer test, Δ > 2 √(2 s² ÷ n).
fn runs_strict(s: f64, delta: f64) -> f64 {
    8.0 * (s / delta).powi(2)
}

/// Student's t with 2 degrees of freedom (3 runs) at 97.5%: its CDF is
/// 1/2 + t ÷ (2 √(2 + t²)), so t² = 2 q² ÷ (1 − q²) with q = 0.95.
fn t_three() -> f64 {
    let q: f64 = 0.95;
    (2.0 * q * q / (1.0 - q * q)).sqrt()
}

/// The share of an M/M/1 queue's requests over `t` seconds: e^(−(μ − λ)t).
fn mm1_over(mu: f64, lam: f64, t: f64) -> f64 {
    (-(mu - lam) * t).exp()
}

/// Where a cut axis must start for `big` and `small` to look `times` apart.
fn cut_for(big: f64, small: f64, times: f64) -> f64 {
    (times * small - big) / (times - 1.0)
}

#[allow(clippy::too_many_lines)]
fn report() -> Lesson {
    let (c_mean, c_s, c_half) = stats(&CATCHUP);
    let over = mm1_over(MU, LAMBDA, 0.2);
    let tails: Vec<Tail> = (0..3).map(|d| Tail::with(d, 200)).collect();
    let r_start = Runs::with(1, 1, 5, 0);
    let fewest: Vec<Option<u32>> = (0..R_SESSIONS.len())
        .map(|s| Runs::with(2, 1, 5, s).fewest())
        .collect();
    let fluke3 = Runs::with(0, 1, 3, 0);
    let fluke30 = Runs::with(0, 1, 30, 0);
    let cut = cut_for(JOB_ONE, JOB_AFTER, 2.0);
    let speed_self = JOB_ONE / JOB_THREE;
    let speed_base = JOB_SINGLE / JOB_THREE;
    let cpu_three = 3.0 * 4.0 * JOB_THREE;
    Lesson::new("capstone", "report", "The report: what you measured and what you would change", 30)
    .summary("Write the report of a system you built so that a stranger can trust it: the claim first, every number with its conditions, percentiles and intervals instead of means, differences tested by runs, graphs that do not mislead, a baseline that may win, the limits stated, the changes ordered by cost, and one command to repeat it.")
    .text(
        r#"
**Who reads it.** The report is the last thing you write and the first thing anyone reads. It has two readers. Someone who hires gives it ten minutes: what did you build, does it work, and can you tell? An engineer may give it an hour, with the repository open beside it, and will check one number to see whether the rest can be trusted. The first reader sets the order: **the claim first**, in one paragraph, with its numbers; everything after it is the evidence, in the order the second reader will check it.

The parts, in that order:

1. **The claim**: what the system does and how well, in numbers, with the conditions they hold under.
2. **What it is**: one diagram, the design document's, and three sentences of context.
3. **The objectives**: a table of objective, measured value, how it was measured, and met or not.
4. **The measurements**: percentiles and intervals, each with its conditions, and the baseline beside them.
5. **The drill**: the record of the operations lesson, with the budget it spent.
6. **What went wrong**: incidents, bugs found by the drill, numbers that surprised you.
7. **What I would change**, ordered by what the measurements say costs most.
8. **How to repeat it**: the commands, where the raw results are, and what was not measured.

This lesson writes Drukte's, and the rules every number in it must keep.
"#,
    )
    .text(
        r#"
**Drukte's first page.** The numbers below are the example's choices, made up to show the form; yours come from your runs.

> On three laptops and a 2-core ARM server, Drukte answered 99.4% of forecast requests within 200 ms at an open-loop 50 requests a second (10 minutes after 1 minute of warm-up, 3 runs, the worst run quoted), and made 99.6% of check-ins queryable within 5 minutes at the mean rate of 28 a second over 7 days. Its forecast beats last week's value for the same hour: a mean absolute error of 7.4 check-ins an hour against 9.8. Not shown: freshness at the peak hour, and availability over 30 days (the system has run for 9).

```
objective      target             measured                 how                          met
freshness      99% within 5 min   99.6%                    writer's histogram, 7 days   at 28/s only
latency        99% within 200 ms  99.4%, p99 151 ms        open loop 50/s, 3 runs       in load tests
availability   99.5% in 30 days   99.9% in 9 days          server's counters            not yet
training       06:00, 30 of 30    9 of 9 nights            run records                  9 nights
```

The table's last column is the honest one. "Met" means the measurement matches the objective's own terms: its rate, its window, its place. Freshness was measured, but not at the peak the objective includes, so it says so instead of "yes". Latency held in three load tests of 10 minutes, not over the 30 days the budget counts, and says that. Availability over 9 days says little about 30: one bad afternoon in the next three weeks could spend the budget.
"#,
    )
    .choice(
        "opening",
        "Which of these is the best first paragraph for Drukte's report?",
        &[
            "\"Drukte is a scalable, real-time forecasting platform built on modern data infrastructure.\"",
            "\"This report describes the design of Drukte, then its implementation, and gives the results in section 7.\"",
            "\"On three laptops and a 2-core ARM server, Drukte answered 99.4% of requests within 200 ms at an open-loop 50 a second (10 minutes, 3 runs), and kept 99.6% of check-ins within 5 minutes at the mean rate; the peak and 30 days of availability were not measured.\"",
            "\"Drukte's mean latency is 38 ms, far below its objective of 200 ms.\"",
        ],
        2,
        "The third is a claim: numbers, the objective each is held against, the machines, the load and how it was applied, how many runs, and what was not measured. A reader who stops after it knows what was built and how far to trust it, and an engineer knows which file to open.

The first says nothing that could be wrong, so it says nothing: \"scalable\" and \"real-time\" are not numbers. The second puts the result where the ten-minute reader will not reach it. The fourth is the tempting one, because it has a number: but a mean is not what the objective counts, and the next steps show a mean of 48 ms beside 2.6% of requests over 200.",
    )
    .text(
        r#"
**A claim is a number with its conditions.** *Measuring without fooling yourself* ended on what a result needs before someone else can repeat it: the machine, the compiler with its version and flags, the input sizes, what was timed, the number of runs, and the statistic with its spread. A system's report needs the same list, widened:

- **the machines**: model, cores, memory, storage, and the network between them;
- **the versions**: the commit of your code, the toolchain, the operating system;
- **the load**: the rate, the mix of requests, the duration, and whether it was **open loop** or closed (*The serving path*: a closed-loop tester stops measuring when the server stalls);
- **the warm-up**, and what was thrown away;
- **how many runs**, and **the spread** between them.

Drukte's conditions block, as it heads the measurements section:

```
machines   laptopone    Ryzen 7 5700U, 16 threads, 14 GB, RTX 3050 Ti 4 GB
           laptoptwo    Core i5-8265U, 8 threads, 7 GB, MX150 2 GB
           laptopthree  Core i7-10510U, 8 threads, 31 GB, no Nvidia GPU
           server       2-core ARM, 12 GB
           laptops on Ubuntu 26.04; disks and network: model, kind, measured speed
versions   the commit, the toolchain's version, the kernel's
load       open loop, 50 requests/s, stations and hours uniform at random,
           1 min warm-up thrown away, then 10 min; 3 runs, the worst quoted
```

The two blanks are deliberate: write what you looked up, not what you remember, and measure the network rather than read it off the router (the lesson "Measuring a network: latency, bandwidth, jitter" of "Networks and interconnects" is named for that).
"#,
    )
    .text(
        &format!(
            r#"
**A mean hides the tail.** "Site Reliability Engineering", chapter 4, "Service Level Objectives": "A simple average can obscure these tail latencies, as well as changes in them", and "Using percentiles for indicators allows you to consider the shape of the distribution and its differing attributes". Drukte's objectives are shares under a limit, so its report quotes percentiles and the share over each limit, never the mean alone.

**A rate wants an interval.** A throughput, a job's time or a speed-up is measured once per run, and runs differ. Report the mean over n runs with the rough 95% interval of *Measuring without fooling yourself*:

```
standard error       = s ÷ √n
rough 95% interval   = mean ± 2 × s ÷ √n
```

with s the standard deviation of the runs. Five runs of the writer's catch-up test, in check-ins a second, the example's: {}. Their mean is {}.
"#,
            CATCHUP.map(|x| tidy(x, 0)).join(", "),
            tidy(c_mean, 0),
        ),
    )
    .about(
        "interval",
        "For those five runs (152, 145, 159, 148, 156 check-ins a second), what is the half-width of the rough 95% interval, 2 × s ÷ √n, with s the standard deviation of the runs (dividing by n − 1)?",
        c_half,
        0.05,
        "check-ins/s",
        &format!(
            "The deviations from 152 are 0, −7, 7, −4 and 4; their squares add to 130, and 130 ÷ 4 = 32.5, so s = {}. Then 2 × {} ÷ √5 = {}. The report says: {} ± {} check-ins a second (5 runs, rough 95% interval).
\nDividing by n, not n − 1, gives s = {} and a half-width of {}: a little too sure, and more so the fewer the runs. Quoting s itself, ± {}, is the other common slip: s describes one run, the interval the mean. And note that 150, the rate the operations lesson's drill assumed, is inside the interval: the model's number was a fair guess, and now there is a measurement to replace it.",
            tidy(c_s, 2),
            tidy(c_s, 2),
            tidy(c_half, 2),
            tidy(c_mean, 0),
            tidy(c_half, 1),
            tidy((130.0_f64 / 5.0).sqrt(), 2),
            tidy(2.0 * (130.0_f64 / 5.0).sqrt() / 5.0_f64.sqrt(), 2),
            tidy(c_s, 1),
        ),
    )
    .hint("Mean first (152), then the squared deviations, divided by 4. The half-width is twice s over √5.")
    .figure(
        fig("crep-tail"),
        &format!(
            "Three servers' latencies, {} requests each, from fixed sequences, the model's choices: **steady** (40 ms plus a short exponential wait), **queueing** (two exponential waits in a row) and **stalls** (fast, except about 2.5% of requests caught in a pause of about half a second or more). Each is scaled so that its mean is exactly {} ms, {} ms and {} ms. Pick one; set the objective's limit. The bars are the share of requests in each 25 ms; the lines mark the mean, the median and the 99th percentile.",
            grouped(T_N as u128),
            tidy(T_MEANS[0], 0),
            tidy(T_MEANS[1], 0),
            tidy(T_MEANS[2], 0),
        ),
    )
    .goal(
        "tail",
        "With the limit at 200 ms, find the server that breaks the objective, 99% within 200 ms, although its mean is the lowest of the three.",
        fig("crep-tail"),
        "limit=200&breaks=1&lowest_mean=1",
        &format!(
            "**Stalls**: a mean of {} ms and a median of {} ms, the lowest of the three on both, and {} of its requests over 200 ms, against the 1% the objective allows. Its 99th percentile is {} ms. **Steady** has the highest mean, {} ms, and the best tail: {} of requests over 200, a 99th percentile of {} ms. **Queueing** sits between, {} over and {} ms.
\nA dashboard of means would rank them the wrong way round, and a report that quoted \"mean latency 48 ms\" would be true and would hide a broken objective. The stall is the garbage-collection pause or the busy neighbour of the design lesson: rare, long, and invisible in every statistic but the tail.",
            tidy(tails[2].mean(), 1),
            tidy(tails[2].median(), 1),
            percent(tails[2].over()),
            tidy(tails[2].p99(), 0),
            tidy(tails[0].mean(), 1),
            percent(tails[0].over()),
            tidy(tails[0].p99(), 0),
            percent(tails[1].over()),
            tidy(tails[1].p99(), 0),
        ),
    )
    .hint("Look at the share over 200 ms, not the mean, for each of the three.")
    .about(
        "over200",
        "The serving lesson's replica does μ = 50 requests a second and receives λ = 30. By the M/M/1 model a request's time in the server is exponential with rate μ − λ, so its mean is 50 ms. What share of requests take longer than 200 ms, in percent?",
        over * 100.0,
        0.05,
        "%",
        &format!(
            "P(time > t) = e^(−(μ − λ)t) = e^(−20 × 0.2) = e⁻⁴ = {}. The objective allows 1%.
\nA report that quoted the mean, 50 ms, a quarter of the limit, would look safe; the share over 200 ms says the objective is broken almost twice over. *The serving path* found the same from the other side: at 30 a second this replica's 99th percentile is {} ms, past the server's 150 ms share. The tempting reading, \"the mean is a quarter of the limit, so nearly everything is inside it\", holds only for a tight distribution, never for a queue.",
            percent(over),
            tidy(100.0_f64.ln() / 20.0 * 1000.0, 0),
        ),
    )
    .hint("Use e^(−(μ − λ)t) with t in seconds: 0.2.")
    .text(
        &format!(
            r#"
**Is a difference real?** A report often says one variant beat another: the job with column pruning, the server with a cache. Each was run n times and each has an interval. The rule of *Measuring without fooling yourself*: when the intervals stand apart, the difference is shown; when they overlap, it is not shown yet, and there are two honest answers, **more runs** or **a smaller claim** ("no difference larger than 5% was seen").

How many runs? Say each variant's runs spread with standard deviation s, and you want to see a difference Δ. Each interval has the half-width 2 s ÷ √n, and they stand apart when Δ is larger than the two half-widths together:

```
Δ > 2 × 2 s ÷ √n     →     n > 16 × (s ÷ Δ)²     runs of each
```

At s = Δ, a 5% spread and a 5% difference, that is 16 runs of each. The measuring lesson's finer test, under which a slight overlap can still show a difference, Δ > 2 √(SE_A² + SE_B²), asks for half as many, 8 × (s ÷ Δ)². Both are **rough**. The 2 in the interval is right only for many runs: with 3 runs, Student's t distribution puts the 95% multiplier at {}, not 2, so a rough interval from 3 runs is less than half as wide as it should be. And s itself is estimated from the runs, so with few of them it can come out small by luck. Plan the runs from the rule; trust the result only from the runs you made.
"#,
            tidy(t_three(), 2),
        ),
    )
    .figure(
        fig("crep-runs"),
        &format!(
            "Drukte's averaging job in two variants, A and B, each run n times; every run is drawn from a fixed sequence, one of four **sessions**. A's true time is {} min; B's is shorter by the difference you pick; both spread by the standard deviation you pick, as a share of {} min. The dots are the runs, the bars the rough 95% intervals, mean ± 2 s ÷ √n with s from the runs. It starts at a 5% difference, 5% spread and 5 runs: {}.",
            tidy(JOB_ONE, 0),
            tidy(JOB_ONE, 0),
            if r_start.separated() {
                "the intervals stand apart"
            } else {
                "the intervals overlap"
            },
        ),
    )
    .goal(
        "fewest",
        "At a 5% difference and a 5% spread, find the fewest runs from which A's and B's intervals stand apart, and stay apart for every number of runs above it, up to 40.",
        fig("crep-runs"),
        "diff=5&spread=5&fewest=1",
        &format!(
            "In session 1, {} runs; the rule said 16. In the other sessions: {}. The rule gives the number of runs at which a typical session separates; any one session can be lucky or unlucky, because the means and the spreads it estimates are themselves drawn from the noise.
\nThat is why you plan from the rule and add a margin, then report the runs you made. At 16 runs of a 35-minute job, each variant costs over 9 hours: a measurement plan prices its runs before it promises a 5% difference.",
            fewest[0].map_or("none".to_owned(), |n| n.to_string()),
            fewest[1..]
                .iter()
                .enumerate()
                .map(|(i, f)| format!(
                    "session {} at {}",
                    i + 2,
                    f.map_or("none".to_owned(), |n| n.to_string())
                ))
                .collect::<Vec<_>>()
                .join(", "),
        ),
    )
    .hint("Raise the runs until the verdict says apart, then check that every number above it stays apart.")
    .goal(
        "fluke",
        "Now make the two variants the same: set the difference to 0%. Find a session and a number of runs, 3, at which the intervals still stand apart.",
        fig("crep-runs"),
        "diff=0&runs=3&sep=1",
        &format!(
            "Session 1 does it. With 3 runs, A's mean is {} min and B's {} min, and the intervals are ± {} and ± {}: apart, and B looks {} slower, though the two are the same program. Raise the runs to 30 and the means come to {} and {}, with intervals that overlap: the difference was never there.
\nTwo things fooled the three runs. The 2 of the rough interval should be {} at 3 runs; with it the half-widths are {} and {}, and the intervals overlap. And A's three runs happened to lie close together, so its s came out small. A report built on three runs per variant can \"show\" a difference that does not exist, and the reader cannot tell from the numbers alone: so quote n with every interval.",
            tidy(fluke3.a().0, 2),
            tidy(fluke3.b().0, 2),
            tidy(fluke3.a().2, 2),
            tidy(fluke3.b().2, 2),
            percent(fluke3.b().0 / fluke3.a().0 - 1.0),
            tidy(fluke30.a().0, 2),
            tidy(fluke30.b().0, 2),
            tidy(t_three(), 2),
            tidy(fluke3.a().2 * t_three() / 2.0, 2),
            tidy(fluke3.b().2 * t_three() / 2.0, 2),
        ),
    )
    .hint("Session 1 is the one the figure starts in. Set the difference to 0% and the runs to 3.")
    .number(
        "runsneed",
        "A change is expected to save 2% of a job's time, and the job's runs spread with a standard deviation of 4% of its time. By the rule n > 16 × (s ÷ Δ)², how many runs of each variant are needed before the rough intervals can stand apart?",
        runs_apart(4.0, 2.0),
        "runs",
        &format!(
            "16 × (4 ÷ 2)² = 16 × 4 = {} runs of each. By the finer test, 8 × 4 = {}.
\nFor Drukte's 35-minute job that is {} hours a variant, or 64 nights if it runs once a night, for a 2% claim. So the report makes the smaller claim instead (\"the change saved 2% in 10 runs of each, within the noise; not shown\"), or first makes s smaller: a quieter machine, as the measuring lesson advised, halves s and quarters the runs. The tempting 16 forgets to square: halving Δ costs four times the runs.",
            tidy(runs_apart(4.0, 2.0), 0),
            tidy(runs_strict(4.0, 2.0), 0),
            tidy(runs_apart(4.0, 2.0) * JOB_ONE / 60.0, 1),
        ),
    )
    .hint("s ÷ Δ = 2. Square it, then multiply by 16.")
    .text(
        r#"
**Graphs that do not mislead.** A reader looks at the graph before the number beside it, so the graph must say what the number says.

- **The axis starts at zero, or says that it does not.** Bars compare by their heights; a cut axis changes the ratio of the heights and leaves the numbers as they were. If you cut it, draw a break on the axis and print the values on the bars.
- **A logarithmic axis says so**, on the axis. It is right for things that span decades (sizes, rates across machines); it turns equal ratios into equal steps, which a reader who does not see it will read as equal differences.
- **Units on both axes**: "minutes", "requests a second", "workers".
- **The points, not only a line**: every run as a dot, so that the spread can be seen, with the line through the means.
- **The same scale** when two graphs are compared side by side, or the reader compares the shapes and not the numbers.
- **Speed-up against the ideal**: draw S = p beside the measured curve, and state T(1), the time on one machine, in seconds, next to it. The next steps show why.
"#,
    )
    .figure(
        fig("crep-axis"),
        &format!(
            "One change to Drukte's averaging job, the example's: {} min before, {} min after, {} less. Pick how the axis is drawn: from zero, cut at a value you set, or logarithmic from 10 to 100 min. The figure gives the ratio of the bars' heights against the ratio of the numbers, and whether the axis says how it is drawn.",
            tidy(JOB_ONE, 1),
            tidy(JOB_AFTER, 1),
            percent(1.0 - JOB_AFTER / JOB_ONE),
        ),
    )
    .goal(
        "doubling",
        "Draw it so that the 4% improvement looks like a doubling: the bar before twice as tall as the bar after.",
        fig("crep-axis"),
        "view=cut&looks_min=1.99&looks_max=2.01",
        &format!(
            "Cut the axis at {} min. The bars are then 35.0 − {} = {} and 33.6 − {} = {} tall: 2 to 1. In general the cut c that makes a ratio r solves (big − c) = r × (small − c), so c = (r × small − big) ÷ (r − 1) = (2 × 33.6 − 35) ÷ 1.
\nThe honest views: from zero, where the bars stand {} to 1, as the numbers do; or the cut one with the break drawn on the axis and both values printed, which a reader can check. The logarithmic axis is no fix for bars: from 10 min the heights stand {} to 1, and bars on a log axis have no zero to stand on. For two numbers, the best graph is often the sentence: \"35.0 to 33.6 min, 4% less\", with its runs and intervals beside it.",
            tidy(cut, 1),
            tidy(cut, 1),
            tidy(JOB_ONE - cut, 1),
            tidy(cut, 1),
            tidy(JOB_AFTER - cut, 1),
            tidy(JOB_ONE / JOB_AFTER, 3),
            tidy((JOB_ONE / 10.0).ln() / (JOB_AFTER / 10.0).ln(), 3),
        ),
    )
    .hint("Pick the cut view. The bars are the values minus the cut; make one twice the other.")
    .text(
        r#"
**Baselines, and the COST of scaling.** A speed-up S(p) = T(1) ÷ T(p), as *Amdahl, Gustafson and the algebra of scaling* defined it, compares a system with itself. A system that wastes most of its time on one machine scales beautifully: the waste divides too. So the report sets the system against **the simplest thing that could work**: one process reading one file on one machine. For the forecast, the simplest thing is last week's value for the same hour, the naive baseline of *The training path*, with its mean absolute error of 9.8 against the model's 7.4. Report the baseline also when it wins: that is a result, and the reader learns more from it than from a speed-up.

Frank McSherry, Michael Isard and Derek G. Murray made this a number in "Scalability! But at what COST?" (HotOS 2015). Their abstract: "We offer a new metric for big data platforms, COST, or the Configuration that Outperforms a Single Thread." "The COST of a given platform for a given problem is the hardware configuration required before the platform outperforms a competent single-threaded implementation." They "survey measurements of data-parallel systems recently reported in SOSP and OSDI, and find that many systems have either a surprisingly large COST, often hundreds of cores, or simply underperform one thread for all of their reported configurations." McSherry's blog post under the same title (15 January 2015) gives PageRank, 20 iterations on the twitter_rv graph: Spark 857 s, Giraph 596 s, GraphX 419 s and GraphLab 249 s, each on 128 cores; one thread, on a laptop, 300 s. "With 128x as many cores, none of the scalable systems consistently out-perform a single thread at PageRank".

The point, exactly: scalability is not performance. A curve of S against p says nothing until T(1) is set beside the time of a competent single-threaded program, and the number to report is how much hardware it takes to beat that program, possibly "none of the configurations measured".
"#,
    )
    .about(
        "cost",
        &format!(
            "Drukte's averaging job, the example's numbers: {} min on one laptop with 4 CPUs, {} min on three laptops with 4 CPUs each. A single-threaded program on laptopone, reading the snapshot's files in turn and adding the counts, takes {} min. What is the three-laptop run's speed-up against the single-threaded program?",
            tidy(JOB_ONE, 0),
            tidy(JOB_THREE, 0),
            tidy(JOB_SINGLE, 0),
        ),
        speed_base,
        0.01,
        "",
        &format!(
            "{} ÷ {} = {}: below 1, so the three laptops are slower than one thread. Against itself the job shows {} ÷ {} = {} on three laptops, an efficiency of {}, a fine-looking curve.
\nIn CPU time it is worse: 3 × 4 CPUs × {} min = {} CPU-minutes, against {} for the single thread, {} times as much. The job's COST, on this cluster, is \"none of the configurations measured\". The report says so, and it goes at the top of what you would change: find where the 35 minutes go on one machine (*Where the time goes*) before adding a fourth laptop. The tempting {} is the speed-up against the system's own single machine, the number the COST paper warns about.",
            tidy(JOB_SINGLE, 0),
            tidy(JOB_THREE, 0),
            tidy(speed_base, 2),
            tidy(JOB_ONE, 0),
            tidy(JOB_THREE, 0),
            tidy(speed_self, 1),
            percent(speed_self / 3.0),
            tidy(JOB_THREE, 0),
            tidy(cpu_three, 0),
            tidy(JOB_SINGLE, 0),
            tidy(cpu_three / JOB_SINGLE, 0),
            tidy(speed_self, 1),
        ),
    )
    .hint("Divide the single thread's time by the three laptops' time.")
    .text(
        r#"
**Negative results and limits, stated plainly.** Say what was not measured (freshness at the peak; availability over 30 days), what failed (the job's COST), and what holds only here. Three laptops are not three hundred machines, and the report says why the numbers would not carry over:

- **The tail of a fan-out.** A job that waits for k workers meets a slow one with chance 1 − 0.99ᵏ (*Design: the write-up before the code*): 3% at three workers, 95% at three hundred.
- **Failures.** With three machines a failure in the night is rare; with three hundred, at the same rate per machine, one a night is ordinary, and the checkpoint interval of *The training path* changes with it.
- **The network.** Three laptops on one network share it with nothing else of the job's; three hundred need the topologies of "Networks and interconnects".
- **The merge.** The coordinator adds 67 200 partials from each worker, a cost that grows with the workers.

**What I would change** is the section that shows judgement. Order it by what the measurements say costs most, not by what was most fun to build. Drukte's: first, the averaging job, which costs 14 times the CPU of one thread for a result one thread gives sooner; second, freshness at the peak, unmeasured, and the objective the operations lesson's first drill broke; third, availability, which needs 30 days of running before it can be claimed at all.

**Repeatability.** One command that builds, one that runs the load and writes the numbers the report quotes, the raw results kept in the repository, and a README a stranger can follow in fifteen minutes. In Drukte's form (the names are the example's):

```bash
cargo build --release
./bench/run.sh --rate 50 --minutes 10 --runs 3 --out results/
```

`results/` holds every run's raw times as CSV, never only the summary, so that a reader can recompute a percentile or an interval. **The honesty rules of this course**, carried into the report: quote only what was run; say what was not run; a number from a model is called a model.
"#,
    )
    .text(
        r#"
**The rubric.** The build is marked against a rubric, and the report's part of it is below, so that you can mark your own report before anyone else does. For each line: **missing**, **adequate** or **strong**.

- **The claim**: missing if the first paragraph has no number; adequate with numbers; strong with numbers, conditions and what was not measured.
- **Objectives**: missing without the table; adequate with measured values; strong when every "met" matches the objective's own rate, window and place.
- **Conditions**: missing without the machines; adequate with machines and load; strong with versions, warm-up, runs and spread, enough to repeat it.
- **Statistics**: missing if means stand alone; adequate with percentiles; strong with intervals and n for every rate, and differences tested.
- **Baseline**: missing without one; adequate with one; strong when its absolute time stands beside the speed-up, and it is reported where it wins.
- **Graphs**: missing without units; adequate with units and points; strong when every cut or logarithmic axis says so and compared graphs share a scale.
- **Limits and changes**: missing if nothing is said to fail; adequate with a list; strong when the changes are ordered by measured cost.
- **Repeatability**: missing without commands; adequate with commands; strong when a stranger repeats a number from the raw results in fifteen minutes.

The last check is the figure's: every claim in the report must have a measurement under it.
"#,
    )
    .figure(
        fig("crep-claims"),
        "Drukte's report as claims, on the left, and the measurements made, on the right, each with its conditions. Press a claim to choose it, then press a measurement to attach it as evidence, or to take it off. The figure marks each claim **supported**, **narrower** (the evidence holds under narrower conditions than the claim states) or **unsupported**. The buttons narrow the chosen claim to what can be claimed, or strike it out.",
    )
    .goal(
        "claims",
        "Make a report with no claim unsupported or narrower than its evidence, by narrowing exactly two claims and striking out none.",
        fig("crep-claims"),
        "unsupported=0&narrower=0&deleted=0&narrowed=2",
        "M1 under latency, M3 under freshness, M4 under training, M5 under the replica drill, M6 under the forecast. Then two claims are wider than their evidence: freshness says every hour, peak included, and M3 measured the mean rate; training says it scales linearly as machines are added, and M4 measured three laptops. Narrow both to what was measured: \"at the mean rate, 28/s\" and \"2.5 times faster on 3 laptops than on 1\".
\nM2, the closed-loop test, supports nothing: it measured while the server let it, which is not the objective's load. Narrowing latency to 25 requests a second loses a claim the open-loop test already supports. Striking out the two wide claims would also leave no unsupported claim, and a weaker report: the reader learns less, and you hide that freshness was measured at all. A narrowed claim keeps the result and says where it stops.",
    )
    .hint("Attach the evidence first, then read which claims say narrower, and what condition each misses.")
    .text(
        "**What you can do now**

- Order a report for its readers: the claim first, then the diagram, the objectives, the measurements, the drill, what went wrong, what you would change, and how to repeat it.
- Write a claim as a number with its conditions: machines, versions, load, warm-up, runs and spread.
- Report percentiles and the share over a limit instead of a mean, and an interval with n for every rate.
- Tell whether a difference is real from two intervals, and work out roughly how many runs a difference needs, knowing why 3 runs fool you.
- Draw graphs whose axes say how they are drawn, with units and points, and speed-up beside the ideal and T(1).
- Set a system against the simplest thing that could work, state its COST, and report it when the baseline wins.
- State limits and negative results plainly, order the changes by measured cost, and make every number repeatable with one command.

Now write the report of your own system, and mark it against the rubric before anyone else reads it.

Next: the lab, a failure drill at a terminal.",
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

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let scale = 10_f64.powi(places as i32);
    let value = (value * scale).round() / scale;
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A fixed scramble of 64 bits (SplitMix64): the figures' only source of
/// disorder, the same on every run.
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A number in [0, 1) from `seed`.
fn unit(seed: u64) -> f64 {
    (mix(seed) >> 11) as f64 / (1_u64 << 53) as f64
}

/// A standard normal number from `seed` (Box–Muller).
fn normal(seed: u64) -> f64 {
    let (u, v) = (unit(2 * seed + 1), unit(2 * seed + 2));
    (-2.0 * (1.0 - u).ln()).sqrt() * (std::f64::consts::TAU * v).cos()
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

/// Whether a flag is `want` ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// A share as a percentage people read: "63.4%", "0.95%".
fn percent(p: f64) -> String {
    let pc = p * 100.0;
    if pc.abs() >= 10.0 {
        format!("{}%", tidy(pc, 1))
    } else if pc.abs() >= 0.01 {
        format!("{}%", tidy(pc, 2))
    } else if p > 0.0 {
        "under 0.01%".to_owned()
    } else {
        "0%".to_owned()
    }
}

// The tails.

/// Requests in each sequence.
const T_N: usize = 10_000;
/// The three servers, and the exact means they are scaled to, in ms.
const T_NAMES: [&str; 3] = ["steady", "queueing", "stalls"];
const T_MEANS: [f64; 3] = [52.0, 50.0, 48.0];
/// The span drawn, in ms, and the width of a bar.
const T_TOP: f64 = 700.0;
const T_BIN: f64 = 25.0;

/// One latency of server `kind`, before scaling, in ms.
fn t_raw(kind: usize, i: u64) -> f64 {
    let base = kind as u64 * 1_000_003 + 3 * i;
    let (u, v, w) = (unit(base + 1), unit(base + 2), unit(base + 3));
    match kind {
        0 => 40.0 - 12.0 * (1.0 - u).ln(),
        1 => -25.0 * (1.0 - u).ln() - 25.0 * (1.0 - v).ln(),
        _ if w < 0.025 => 450.0 - 100.0 * (1.0 - u).ln(),
        _ => 22.0 - 8.0 * (1.0 - u).ln(),
    }
}

/// A server's latencies, sorted, scaled to its mean.
fn t_sorted(kind: usize) -> Vec<f64> {
    let raw: Vec<f64> = (0..T_N as u64).map(|i| t_raw(kind, i)).collect();
    let factor = T_MEANS[kind] / (raw.iter().sum::<f64>() / T_N as f64);
    let mut xs: Vec<f64> = raw.into_iter().map(|x| x * factor).collect();
    xs.sort_by(f64::total_cmp);
    xs
}

/// Three latency distributions whose means look alike.
#[derive(Clone, Debug)]
pub struct Tail {
    dist: usize,
    limit: u32,
    xs: [Vec<f64>; 3],
}

impl Tail {
    pub fn new(spec: &FigureSpec) -> Self {
        Self::with(
            stop(spec.number("dist", 0.0), 0, 2) as usize,
            stop(spec.number("limit", 200.0) / 10.0, 5, 40) * 10,
        )
    }

    fn with(dist: usize, limit: u32) -> Self {
        Self {
            dist,
            limit,
            xs: [t_sorted(0), t_sorted(1), t_sorted(2)],
        }
    }

    fn of(&self, d: usize) -> &[f64] {
        &self.xs[d]
    }

    fn mean_of(&self, d: usize) -> f64 {
        self.of(d).iter().sum::<f64>() / self.of(d).len() as f64
    }

    fn mean(&self) -> f64 {
        self.mean_of(self.dist)
    }

    /// The smallest time that at least `num` per 1 000 do not exceed.
    fn quantile(&self, num: usize) -> f64 {
        let xs = self.of(self.dist);
        let k = (xs.len() * num).div_ceil(1000).max(1);
        xs[k - 1]
    }

    fn median(&self) -> f64 {
        self.quantile(500)
    }

    fn p99(&self) -> f64 {
        self.quantile(990)
    }

    /// The share over the limit.
    fn over(&self) -> f64 {
        let xs = self.of(self.dist);
        let within = xs.partition_point(|x| *x <= f64::from(self.limit));
        (xs.len() - within) as f64 / xs.len() as f64
    }

    fn breaks(&self) -> bool {
        self.over() > 0.01
    }

    fn lowest_mean(&self) -> bool {
        (0..3).all(|d| d == self.dist || self.mean_of(d) > self.mean())
    }
}

impl Figure for Tail {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (l, r, top, bottom) = (40.0, 392.0, 50.0, 226.0);
        let x_of = |ms: f64| l + (r - l) * ms.clamp(0.0, T_TOP) / T_TOP;
        let xs = self.of(self.dist);
        let n = xs.len() as f64;
        let bins = (T_TOP / T_BIN) as usize;
        let mut counts = vec![0usize; bins];
        for x in xs {
            let b = ((x / T_BIN) as usize).min(bins - 1);
            counts[b] += 1;
        }
        let tallest = counts.iter().copied().max().unwrap_or(1).max(1) as f64;
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "Means: steady {} ms, queueing {} ms, stalls {} ms",
                tidy(self.mean_of(0), 0),
                tidy(self.mean_of(1), 0),
                tidy(self.mean_of(2), 0)
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small lf-bold",
            &format!(
                "{}: median {} ms, 99th percentile {} ms",
                T_NAMES[self.dist],
                tidy(self.median(), 0),
                tidy(self.p99(), 0)
            ),
        );
        svg.rect((l, top, r - l, bottom - top), 2.0, "lf-box");
        for (b, c) in counts.iter().enumerate() {
            if *c == 0 {
                continue;
            }
            let h = ((bottom - top - 4.0) * (*c as f64) / tallest).max(1.5);
            let x0 = x_of(b as f64 * T_BIN);
            let over = (b as f64 * T_BIN) >= f64::from(self.limit);
            svg.rect(
                (x0 + 1.0, bottom - h, x_of(T_BIN) - l - 2.0, h),
                0.0,
                if over { "lf-fill-bad" } else { "lf-c1" },
            );
        }
        for ms in [0.0, 100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0] {
            // The last label ends at the chart's edge, inside the figure.
            let (x, class) = if ms == T_TOP {
                (r + 2.0, "lf-end lf-tiny lf-muted")
            } else {
                (x_of(ms), "lf-mid lf-tiny lf-muted")
            };
            svg.text((x, bottom + 14.0), class, &tidy(ms, 0));
        }
        svg.text(
            (r, bottom + 28.0),
            "lf-end lf-tiny lf-muted",
            "ms (beyond 700 at the edge)",
        );
        svg.text((l - 4.0, top + 10.0), "lf-end lf-tiny lf-muted", "share");
        let xl = x_of(f64::from(self.limit));
        svg.line((xl, top), (xl, bottom), "lf-bad-line lf-dash");
        svg.text(
            (xl + 3.0, top + 12.0),
            "lf-small lf-bad",
            &format!("limit {} ms", self.limit),
        );
        let marks = [
            (self.mean(), "mean", 28.0),
            (self.median(), "median", 44.0),
            (self.p99(), "p99", 60.0),
        ];
        for (ms, label, dy) in marks {
            let x = x_of(ms);
            svg.line((x, top + dy - 8.0), (x, bottom), "lf-accent-line lf-thin");
            let (tx, class) = if x > r - 60.0 {
                (x - 3.0, "lf-end lf-tiny lf-accent")
            } else {
                (x + 3.0, "lf-tiny lf-accent")
            };
            svg.text((tx, top + dy), class, label);
        }
        svg.text(
            (8.0, 278.0),
            if self.breaks() {
                "lf-small lf-bad"
            } else {
                "lf-small lf-good"
            },
            &format!(
                "{} of {} requests over {} ms: {}",
                percent(self.over()),
                grouped(n as u128),
                self.limit,
                if self.breaks() {
                    "breaks 99% within the limit"
                } else {
                    "keeps 99% within the limit"
                }
            ),
        );
        svg.text(
            (8.0, 298.0),
            "lf-small lf-muted",
            if self.lowest_mean() {
                "Its mean is the lowest of the three."
            } else {
                "Its mean is not the lowest of the three."
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("dist", "Server", &T_NAMES, self.dist),
            slider(
                "limit",
                "Objective's limit",
                (50.0, 400.0, 10.0),
                f64::from(self.limit),
                format!("{} ms", self.limit),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("dist") {
            self.dist = i.min(2);
        }
        if let Some(v) = action.set("limit") {
            self.limit = stop(v / 10.0, 5, 40) * 10;
        }
    }

    fn readout(&self) -> String {
        format!(
            "The {} server has a mean of {} ms, a median of {} ms and a 99th percentile of {} ms; {} of its requests take longer than {} ms, so it {} an objective of 99% within that limit.",
            T_NAMES[self.dist],
            tidy(self.mean(), 1),
            tidy(self.median(), 1),
            tidy(self.p99(), 0),
            percent(self.over()),
            self.limit,
            if self.breaks() { "breaks" } else { "keeps" },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "limit" => is(want, f64::from(self.limit)),
            "dist" => want == T_NAMES[self.dist],
            "breaks" => flag(want, self.breaks()),
            "lowest_mean" => flag(want, self.lowest_mean()),
            _ => false,
        })
    }
}

// The runs.

/// The differences B is faster by, and the spreads, in per cent.
const R_DIFFS: [u32; 4] = [0, 2, 5, 10];
const R_SPREADS: [u32; 3] = [2, 5, 10];
/// The most runs.
const R_MAX: u32 = 40;
/// The four sessions' places in the fixed sequence.
const R_SESSIONS: [u64; 4] = [363, 1, 2, 11];
/// The span drawn, in minutes.
const R_LO: f64 = 22.0;
const R_HI: f64 = 44.0;

/// Two variants of a job, each run n times.
#[derive(Clone, Debug)]
pub struct Runs {
    diff: usize,
    spread: usize,
    runs: u32,
    session: usize,
}

impl Runs {
    pub fn new(spec: &FigureSpec) -> Self {
        let d = spec.number("diff", 5.0);
        let s = spec.number("spread", 5.0);
        Self::with(
            R_DIFFS
                .iter()
                .position(|v| (f64::from(*v) - d).abs() < 1e-9)
                .unwrap_or(2),
            R_SPREADS
                .iter()
                .position(|v| (f64::from(*v) - s).abs() < 1e-9)
                .unwrap_or(1),
            stop(spec.number("runs", 5.0), 2, R_MAX),
            stop(spec.number("session", 1.0) - 1.0, 0, 3) as usize,
        )
    }

    fn with(diff: usize, spread: usize, runs: u32, session: usize) -> Self {
        Self {
            diff,
            spread,
            runs,
            session,
        }
    }

    fn sd(&self) -> f64 {
        JOB_ONE * f64::from(R_SPREADS[self.spread]) / 100.0
    }

    /// The runs of variant `v` (0 is A, 1 is B), `n` of them.
    fn draws(&self, v: u64, n: u32) -> Vec<f64> {
        let mean = if v == 0 {
            JOB_ONE
        } else {
            JOB_ONE * (1.0 - f64::from(R_DIFFS[self.diff]) / 100.0)
        };
        let base = R_SESSIONS[self.session] * 10_007 + v * 1009;
        (0..u64::from(n))
            .map(|i| mean + self.sd() * normal(base + i))
            .collect()
    }

    fn a(&self) -> (f64, f64, f64) {
        stats(&self.draws(0, self.runs))
    }

    fn b(&self) -> (f64, f64, f64) {
        stats(&self.draws(1, self.runs))
    }

    fn separated_at(&self, n: u32) -> bool {
        let (a, b) = (stats(&self.draws(0, n)), stats(&self.draws(1, n)));
        (a.0 - b.0).abs() > a.2 + b.2
    }

    fn separated(&self) -> bool {
        self.separated_at(self.runs)
    }

    /// The fewest runs from which the intervals stand apart up to the most.
    fn fewest(&self) -> Option<u32> {
        let mut from = None;
        for n in (2..=R_MAX).rev() {
            if self.separated_at(n) {
                from = Some(n);
            } else {
                break;
            }
        }
        from
    }
}

impl Figure for Runs {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (l, r) = (40.0, 390.0);
        let x_of = |m: f64| l + (r - l) * (m.clamp(R_LO, R_HI) - R_LO) / (R_HI - R_LO);
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "Session {}: B truly {}% faster, spread {}%, {} runs of each",
                self.session + 1,
                R_DIFFS[self.diff],
                R_SPREADS[self.spread],
                self.runs
            ),
        );
        let rows = [(0_u64, "A", 70.0), (1_u64, "B", 150.0)];
        for (v, name, y) in rows {
            let xs = self.draws(v, self.runs);
            let (m, _, h) = stats(&xs);
            svg.text((8.0, y + 4.0), "lf-big", name);
            svg.line((l, y), (r, y), "lf-rule");
            for x in &xs {
                svg.circle((x_of(*x), y - 14.0), 3.0, "lf-dot");
            }
            svg.rect(
                (
                    x_of(m - h),
                    y + 4.0,
                    (x_of(m + h) - x_of(m - h)).max(2.0),
                    10.0,
                ),
                2.0,
                if v == 0 { "lf-c1" } else { "lf-c2" },
            );
            svg.line((x_of(m), y), (x_of(m), y + 18.0), "lf-line");
            svg.text(
                ((x_of(m)).clamp(l + 60.0, r - 60.0), y + 32.0),
                "lf-mid lf-small",
                &format!("{} ± {} min", tidy(m, 2), tidy(h, 2)),
            );
        }
        let base = 210.0;
        svg.line((l, base), (r, base), "lf-line");
        let mut t = R_LO;
        while t <= R_HI + 1e-9 {
            let x = x_of(t);
            svg.line((x, base), (x, base + 4.0), "lf-line");
            svg.text((x, base + 16.0), "lf-mid lf-tiny lf-muted", &tidy(t, 0));
            t += 2.0;
        }
        svg.text((r, base + 30.0), "lf-end lf-tiny lf-muted", "minutes");
        let sep = self.separated();
        svg.text(
            (8.0, 270.0),
            if sep {
                "lf-small lf-good"
            } else {
                "lf-small lf-warn"
            },
            if sep {
                "The intervals stand apart: a difference is shown."
            } else {
                "The intervals overlap: no difference is shown."
            },
        );
        svg.text(
            (8.0, 290.0),
            "lf-small lf-muted",
            &match self.fewest() {
                Some(n) => format!("In this session they stay apart from {n} runs on."),
                None => format!("In this session they do not stay apart up to {R_MAX} runs."),
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("diff", "B faster by", &["0%", "2%", "5%", "10%"], self.diff),
            pick("spread", "Spread", &["2%", "5%", "10%"], self.spread),
            slider(
                "runs",
                "Runs of each",
                (2.0, f64::from(R_MAX), 1.0),
                f64::from(self.runs),
                format!("{} runs", self.runs),
            ),
            pick("session", "Session", &["1", "2", "3", "4"], self.session),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("diff") {
            self.diff = i.min(R_DIFFS.len() - 1);
        }
        if let Some(i) = action.picked("spread") {
            self.spread = i.min(R_SPREADS.len() - 1);
        }
        if let Some(v) = action.set("runs") {
            self.runs = stop(v, 2, R_MAX);
        }
        if let Some(i) = action.picked("session") {
            self.session = i.min(R_SESSIONS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let (a, b) = (self.a(), self.b());
        format!(
            "In session {}, with {} runs of each, A takes {} ± {} min and B {} ± {} min, so the intervals {}; B is truly {}% faster and the runs spread by {}%.",
            self.session + 1,
            self.runs,
            tidy(a.0, 2),
            tidy(a.2, 2),
            tidy(b.0, 2),
            tidy(b.2, 2),
            if self.separated() {
                "stand apart"
            } else {
                "overlap"
            },
            R_DIFFS[self.diff],
            R_SPREADS[self.spread],
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "diff" => is(want, f64::from(R_DIFFS[self.diff])),
            "spread" => is(want, f64::from(R_SPREADS[self.spread])),
            "runs" => is(want, f64::from(self.runs)),
            "session" => is(want, (self.session + 1) as f64),
            "sep" => flag(want, self.separated()),
            "fewest" => flag(want, self.fewest() == Some(self.runs)),
            _ => false,
        })
    }
}

// The axis.

/// The views on offer.
const A_VIEWS: [&str; 3] = ["zero", "cut", "log"];
/// The cut's range, in minutes.
const A_CUT_MIN: f64 = 20.0;
const A_CUT_MAX: f64 = 33.5;
/// The logarithmic axis's ends, in minutes.
const A_LOG_LO: f64 = 10.0;
const A_LOG_HI: f64 = 100.0;

/// One pair of measurements drawn on three kinds of axis.
#[derive(Clone, Debug)]
pub struct Axis {
    view: usize,
    /// The cut, in tenths of a minute.
    cut: u32,
    said: bool,
}

impl Axis {
    pub fn new(spec: &FigureSpec) -> Self {
        let view = spec.number("view", 0.0);
        Self {
            view: stop(view, 0, 2) as usize,
            cut: stop(spec.number("cut", 30.0) * 10.0, 200, 335),
            said: spec.flag("said"),
        }
    }

    fn cut(&self) -> f64 {
        f64::from(self.cut) / 10.0
    }

    /// Where the axis begins, and the height a value gets above it, on a
    /// scale where the axis's top is 1.
    fn height(&self, value: f64) -> f64 {
        match self.view {
            0 => value / 40.0,
            1 => (value - self.cut()) / (40.0 - self.cut()),
            _ => (value / A_LOG_LO).ln() / (A_LOG_HI / A_LOG_LO).ln(),
        }
    }

    /// How many times taller the bar before is than the bar after.
    fn looks(&self) -> f64 {
        self.height(JOB_ONE) / self.height(JOB_AFTER)
    }

    fn honest(&self) -> bool {
        self.view == 0 || (self.view == 1 && self.said)
    }
}

impl Figure for Axis {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (l, top, bottom) = (70.0, 30.0, 240.0);
        let y_of = |h: f64| bottom - (bottom - top) * h.clamp(0.0, 1.0);
        svg.line((l, top), (l, bottom), "lf-line");
        svg.line((l, bottom), (390.0, bottom), "lf-line");
        let ticks: Vec<f64> = match self.view {
            0 => vec![0.0, 10.0, 20.0, 30.0, 40.0],
            1 => {
                let c = self.cut();
                vec![c, c + (40.0 - c) / 2.0, 40.0]
            }
            _ => vec![10.0, 20.0, 50.0, 100.0],
        };
        for t in ticks {
            let y = y_of(self.height(t));
            svg.line((l - 4.0, y), (l, y), "lf-line");
            svg.text((l - 7.0, y + 4.0), "lf-end lf-tiny lf-muted", &tidy(t, 1));
        }
        svg.text((8.0, 18.0), "lf-small", "minutes");
        if self.said && self.view == 1 {
            let y = bottom - 10.0;
            svg.path(
                &format!("M{} {} l8 -4 l-8 -4", l - 4.0, y + 4.0),
                "lf-none lf-bad-line",
            );
            svg.text((l + 6.0, bottom - 4.0), "lf-tiny lf-bad", "axis cut");
        }
        if self.said && self.view == 2 {
            svg.text((l + 6.0, top + 10.0), "lf-tiny lf-bad", "logarithmic axis");
        }
        let bars = [(JOB_ONE, "before", 130.0), (JOB_AFTER, "after", 260.0)];
        for (value, name, x) in bars {
            let y = y_of(self.height(value));
            svg.rect((x, y, 70.0, bottom - y), 2.0, "lf-c1");
            svg.text(
                (x + 35.0, y - 6.0),
                "lf-mid lf-small",
                &format!("{} min", tidy(value, 1)),
            );
            svg.text((x + 35.0, bottom + 16.0), "lf-mid lf-small", name);
        }
        svg.text(
            (8.0, 282.0),
            "lf-small",
            &format!(
                "The numbers: {} to 1. The bars: {} to 1.",
                tidy(JOB_ONE / JOB_AFTER, 3),
                tidy(self.looks(), 3)
            ),
        );
        svg.text(
            (8.0, 302.0),
            if self.honest() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            match (self.view, self.said) {
                (0, _) => "From zero: the heights compare as the numbers do.",
                (1, true) => "Cut, and the axis says so: a reader can check.",
                (1, false) => "Cut, and nothing says so: the heights mislead.",
                _ => "Bars on a log axis: there is no zero to stand on.",
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("view", "Axis", &A_VIEWS, self.view),
            slider(
                "cut",
                "Cut axis starts at",
                (A_CUT_MIN, A_CUT_MAX, 0.1),
                self.cut(),
                format!("{} min", tidy(self.cut(), 1)),
            ),
            toggle("said", "Say so on the axis", self.said),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("view") {
            self.view = i.min(2);
        }
        if let Some(v) = action.set("cut") {
            self.cut = stop(v * 10.0, 200, 335);
        }
        if action.pressed() == Some("said") {
            self.said = !self.said;
        }
    }

    fn readout(&self) -> String {
        let how = match self.view {
            0 => "from zero".to_owned(),
            1 => format!("cut at {} min", tidy(self.cut(), 1)),
            _ => "on a logarithmic axis from 10 min".to_owned(),
        };
        format!(
            "Drawn {how}{}, the bar for {} min is {} times as tall as the bar for {} min, though the numbers differ by a factor of {}.",
            if self.said && self.view > 0 {
                ", which the axis says"
            } else {
                ""
            },
            tidy(JOB_ONE, 1),
            tidy(self.looks(), 3),
            tidy(JOB_AFTER, 1),
            tidy(JOB_ONE / JOB_AFTER, 3),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "view" => want == A_VIEWS[self.view],
            "looks_min" => at_least(want, self.looks()),
            "looks_max" => at_most(want, self.looks()),
            "honest" => flag(want, self.honest()),
            _ => false,
        })
    }
}

// The claims.

/// A claim: its two lines, the kind of evidence it needs, the conditions
/// it states, and its narrowed lines and conditions when it has them.
struct Claim {
    lines: [&'static str; 2],
    kind: &'static str,
    needs: &'static [&'static str],
    narrow: Option<([&'static str; 2], &'static [&'static str])>,
}

/// A measurement: its two lines, its kind, the conditions it covers.
struct Measure {
    lines: [&'static str; 2],
    kind: &'static str,
    covers: &'static [&'static str],
}

const CLAIMS: [Claim; 5] = [
    Claim {
        lines: [
            "C1 latency: 99% within 200 ms",
            "at the peak, 50 requests/s",
        ],
        kind: "lat",
        needs: &["open", "peak"],
        narrow: Some((
            ["C1 latency: 99% within 200 ms", "at 25 requests/s"],
            &["open"],
        )),
    },
    Claim {
        lines: ["C2 freshness: 99% in 5 min,", "every hour, peak included"],
        kind: "fresh",
        needs: &["mean", "peak"],
        narrow: Some((
            ["C2 freshness: 99% in 5 min,", "at the mean rate, 28/s"],
            &["mean"],
        )),
    },
    Claim {
        lines: ["C3 training scales linearly", "as machines are added"],
        kind: "scale",
        needs: &["three", "more"],
        narrow: Some((
            ["C3 training: 2.5 times faster", "on 3 laptops than on 1"],
            &["three"],
        )),
    },
    Claim {
        lines: ["C4 both serving objectives", "hold with a replica killed"],
        kind: "drill",
        needs: &["replica"],
        narrow: None,
    },
    Claim {
        lines: ["C5 the forecast beats last", "week's value for the hour"],
        kind: "model",
        needs: &["heldout"],
        narrow: None,
    },
];

const MEASURES: [Measure; 6] = [
    Measure {
        lines: ["M1 open loop, 50/s, 10 min,", "1 min warm-up, 3 runs"],
        kind: "lat",
        covers: &["open", "peak"],
    },
    Measure {
        lines: ["M2 closed loop, 1 connection,", "10 min"],
        kind: "lat",
        covers: &[],
    },
    Measure {
        lines: ["M3 freshness over 7 days of", "simulated check-ins at 28/s"],
        kind: "fresh",
        covers: &["mean"],
    },
    Measure {
        lines: ["M4 averaging job on 1, 2, 3", "laptops, 5 runs each"],
        kind: "scale",
        covers: &["three"],
    },
    Measure {
        lines: ["M5 drill: a replica killed", "at the peak for 10 min"],
        kind: "drill",
        covers: &["replica"],
    },
    Measure {
        lines: ["M6 held-out week: MAE 7.4,", "last week's value 9.8"],
        kind: "model",
        covers: &["heldout"],
    },
];

/// What a missing condition is called.
fn condition_name(c: &str) -> &'static str {
    match c {
        "open" => "an open loop",
        "peak" => "the peak",
        "mean" => "the mean rate",
        "three" => "3 laptops",
        "more" => "more machines",
        "replica" => "a killed replica",
        _ => "a held-out week",
    }
}

/// Where a claim stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Supported,
    Narrower,
    Unsupported,
    Deleted,
}

/// The report's claims and the measurements attached to them.
#[derive(Clone, Debug)]
pub struct Claims {
    chosen: usize,
    attached: [[bool; 6]; 5],
    narrowed: [bool; 5],
    deleted: [bool; 5],
}

impl Claims {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            chosen: 0,
            attached: [[false; 6]; 5],
            narrowed: [false; 5],
            deleted: [false; 5],
        }
    }

    fn lines(&self, c: usize) -> [&'static str; 2] {
        match CLAIMS[c].narrow {
            Some((lines, _)) if self.narrowed[c] => lines,
            _ => CLAIMS[c].lines,
        }
    }

    fn needs(&self, c: usize) -> &'static [&'static str] {
        match CLAIMS[c].narrow {
            Some((_, needs)) if self.narrowed[c] => needs,
            _ => CLAIMS[c].needs,
        }
    }

    /// The conditions the claim states and its best evidence lacks, with
    /// that evidence, when any evidence of its kind is attached.
    fn best(&self, c: usize) -> Option<(usize, Vec<&'static str>)> {
        (0..MEASURES.len())
            .filter(|m| self.attached[c][*m] && MEASURES[*m].kind == CLAIMS[c].kind)
            .filter(|m| !MEASURES[*m].covers.is_empty())
            .map(|m| {
                let missing: Vec<&'static str> = self
                    .needs(c)
                    .iter()
                    .copied()
                    .filter(|n| !MEASURES[m].covers.contains(n))
                    .collect();
                (m, missing)
            })
            .min_by_key(|(_, missing)| missing.len())
    }

    fn status(&self, c: usize) -> Status {
        if self.deleted[c] {
            return Status::Deleted;
        }
        match self.best(c) {
            None => Status::Unsupported,
            Some((_, missing)) if missing.is_empty() => Status::Supported,
            Some(_) => Status::Narrower,
        }
    }

    fn count(&self, s: Status) -> usize {
        (0..CLAIMS.len()).filter(|c| self.status(*c) == s).count()
    }

    fn narrowed_count(&self) -> usize {
        (0..CLAIMS.len())
            .filter(|c| self.narrowed[*c] && !self.deleted[*c])
            .count()
    }

    fn status_text(&self, c: usize) -> String {
        let evidence: Vec<String> = (0..MEASURES.len())
            .filter(|m| self.attached[c][*m])
            .map(|m| format!("M{}", m + 1))
            .collect();
        let with = if evidence.is_empty() {
            String::new()
        } else {
            format!(" ({})", evidence.join(", "))
        };
        match self.status(c) {
            Status::Deleted => "struck out".to_owned(),
            Status::Supported => format!("supported{with}"),
            Status::Unsupported => format!("unsupported{with}"),
            Status::Narrower => {
                let missing = self.best(c).map(|(_, m)| m).unwrap_or_default();
                format!(
                    "narrower: not at {}",
                    missing
                        .iter()
                        .map(|m| condition_name(m))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        }
    }
}

impl Figure for Claims {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 16.0), "lf-small lf-bold", "Claims");
        svg.text((206.0, 16.0), "lf-small lf-bold", "Measurements");
        for c in 0..CLAIMS.len() {
            let y = 24.0 + c as f64 * 56.0;
            let lines = self.lines(c);
            let status = self.status(c);
            let label = format!("Claim {}: {} {}", c + 1, lines[0], lines[1]);
            let chosen = c == self.chosen;
            let fill = match status {
                Status::Supported => "lf-fill-good",
                Status::Narrower => "lf-fill-warn",
                Status::Unsupported => "lf-fill-bad",
                Status::Deleted => "lf-soft",
            };
            let text = self.status_text(c);
            svg.hit(&format!("claim:{c}"), &label, |s| {
                s.rect(
                    (4.0, y, 194.0, 50.0),
                    4.0,
                    &format!("lf-box {fill}{}", if chosen { " lf-chosen" } else { "" }),
                );
                let muted = if status == Status::Deleted {
                    " lf-muted"
                } else {
                    ""
                };
                s.text((10.0, y + 15.0), &format!("lf-small{muted}"), lines[0]);
                s.text((10.0, y + 29.0), &format!("lf-small{muted}"), lines[1]);
                s.text((10.0, y + 44.0), "lf-tiny lf-bold", &text);
            });
        }
        for (m, measure) in MEASURES.iter().enumerate() {
            let y = 24.0 + m as f64 * 47.0;
            let on = self.attached[self.chosen][m];
            let label = format!(
                "Measurement {}: {} {}, {}",
                m + 1,
                measure.lines[0],
                measure.lines[1],
                if on {
                    "attached to the chosen claim"
                } else {
                    "not attached"
                }
            );
            svg.hit(&format!("measure:{m}"), &label, |s| {
                s.rect(
                    (202.0, y, 194.0, 42.0),
                    4.0,
                    if on {
                        "lf-box lf-c2 lf-chosen"
                    } else {
                        "lf-box"
                    },
                );
                s.text((208.0, y + 16.0), "lf-small", measure.lines[0]);
                s.text((208.0, y + 32.0), "lf-small", measure.lines[1]);
            });
        }
        svg.text(
            (8.0, 318.0),
            "lf-small",
            &format!(
                "{} supported, {} narrower, {} unsupported, {} struck out; {} narrowed",
                self.count(Status::Supported),
                self.count(Status::Narrower),
                self.count(Status::Unsupported),
                self.count(Status::Deleted),
                self.narrowed_count(),
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let c = self.chosen;
        vec![
            button(
                "narrow",
                if self.narrowed[c] {
                    "Widen the chosen claim again"
                } else {
                    "Narrow the chosen claim"
                },
                CLAIMS[c].narrow.is_some() && !self.deleted[c],
            ),
            button(
                "strike",
                if self.deleted[c] {
                    "Restore the chosen claim"
                } else {
                    "Strike out the chosen claim"
                },
                true,
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(c) = action.hit("claim:").and_then(|c| c.parse::<usize>().ok()) {
            self.chosen = c.min(CLAIMS.len() - 1);
        }
        if let Some(m) = action.hit("measure:").and_then(|m| m.parse::<usize>().ok())
            && m < MEASURES.len()
            && !self.deleted[self.chosen]
        {
            let cell = &mut self.attached[self.chosen][m];
            *cell = !*cell;
        }
        match action.pressed() {
            Some("narrow")
                if CLAIMS[self.chosen].narrow.is_some() && !self.deleted[self.chosen] =>
            {
                self.narrowed[self.chosen] = !self.narrowed[self.chosen];
            }
            Some("strike") => self.deleted[self.chosen] = !self.deleted[self.chosen],
            Some("reset") => *self = Self::new(&FigureSpec::default()),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let parts: Vec<String> = (0..CLAIMS.len())
            .map(|c| format!("claim {} {}", c + 1, self.status_text(c)))
            .collect();
        format!("Claim {} is chosen; {}.", self.chosen + 1, parts.join("; "))
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "unsupported" => is(want, self.count(Status::Unsupported) as f64),
            "narrower" => is(want, self.count(Status::Narrower) as f64),
            "supported" => is(want, self.count(Status::Supported) as f64),
            "deleted" => is(want, self.count(Status::Deleted) as f64),
            "narrowed" => is(want, self.narrowed_count() as f64),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Question, Step};

    use super::*;

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a Question {
        let id = format!("{}.{key}", lesson.id);
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    fn number(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            _ => panic!("{key} is not a number"),
        }
    }

    fn words(lesson: &Lesson) -> String {
        let mut all = String::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push_str(body),
                Step::Figure { caption, .. } => all.push_str(caption),
                Step::Question(q) => {
                    all.push_str(&q.prompt);
                    all.push_str(&q.explain);
                    all.push_str(&q.hint);
                    if let Answer::Choice { options, .. } | Answer::Multi { options, .. } =
                        &q.answer
                    {
                        all.push_str(&options.join("\n"));
                    }
                }
            }
            all.push('\n');
        }
        all.replace('\u{202f}', " ")
    }

    fn set(f: &mut dyn Figure, id: &str, v: f64) {
        f.act(&Action::Set(id.to_owned(), v));
    }

    fn choose(f: &mut dyn Figure, id: &str, i: usize) {
        f.act(&Action::Pick(id.to_owned(), i));
    }

    fn hit(f: &mut dyn Figure, id: &str) {
        f.act(&Action::Hit(id.to_owned()));
    }

    fn press(f: &mut dyn Figure, id: &str) {
        f.act(&Action::Press(id.to_owned()));
    }

    #[test]
    fn the_lesson_keeps_the_shape_it_promises() {
        let lesson = report();
        assert_eq!(lesson.id, "capstone.report");
        assert_eq!(
            lesson.title,
            "The report: what you measured and what you would change"
        );
        let n = lesson.steps.len();
        assert!((22..=25).contains(&n), "{n} steps");
        assert_eq!(lesson.questions().count(), 10);
        let figures: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["crep-tail", "crep-runs", "crep-axis", "crep-claims"]
        );
        let mut texts = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps.get(i + 1), Some(Step::Question(_))));
            }
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three texts in a row at step {i}");
        }
        let count = |f: fn(&Answer) -> bool| lesson.questions().filter(|q| f(&q.answer)).count();
        assert!(count(|a| matches!(a, Answer::Goal { .. })) >= 2);
        assert!(count(|a| matches!(a, Answer::Number { .. })) >= 3);
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: the lab, a failure drill at a terminal."));
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let lesson = report();
        let all = words(&lesson);
        assert!(!all.contains('\u{2014}'), "an em dash");
        for c in all.chars() {
            assert!(
                !('\u{300}'..='\u{36f}').contains(&c),
                "a combining character"
            );
        }
        for american in [
            "color",
            "behavior ",
            "center ",
            "analyze",
            "organize",
            "optimize",
            "artifact",
            "utilization",
        ] {
            assert!(!all.contains(american), "{american}");
        }
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        assert!(!all.contains("NaN") && !all.contains("none runs"));
    }

    #[test]
    fn the_arithmetic() {
        let (m, s, h) = stats(&CATCHUP);
        assert!((m - 152.0).abs() < 1e-12);
        assert!((s - 32.5_f64.sqrt()).abs() < 1e-12);
        assert!((h - 2.0 * 32.5_f64.sqrt() / 5.0_f64.sqrt()).abs() < 1e-12);
        assert!((h - 5.099).abs() < 0.001);
        let lesson = report();
        assert!((number(&lesson, "interval") - h).abs() < 1e-12);
        // e^-4.
        assert!((number(&lesson, "over200") - 1.8316).abs() < 1e-3);
        assert!((mm1_over(MU, LAMBDA, 0.2) - (-4.0_f64).exp()).abs() < 1e-15);
        assert!((runs_apart(1.0, 1.0) - 16.0).abs() < 1e-12);
        assert!((number(&lesson, "runsneed") - 64.0).abs() < 1e-12);
        assert!((runs_strict(4.0, 2.0) - 32.0).abs() < 1e-12);
        // Student's t at 97.5% with 2 degrees of freedom is 4.303.
        let t = t_three();
        assert!((t - 4.3027).abs() < 1e-4);
        let cdf = 0.5 + t / (2.0 * (2.0 + t * t).sqrt());
        assert!((cdf - 0.975).abs() < 1e-12);
        // The cut that doubles the bars.
        assert!((cut_for(JOB_ONE, JOB_AFTER, 2.0) - 32.2).abs() < 1e-9);
        assert!((1.0 - JOB_AFTER / JOB_ONE - 0.04).abs() < 1e-12);
        // Speed-ups and CPU time.
        assert!((number(&lesson, "cost") - 12.0 / 14.0).abs() < 1e-12);
        assert!((JOB_ONE / JOB_THREE - 2.5).abs() < 1e-12);
        assert!((3.0 * 4.0 * JOB_THREE - 168.0).abs() < 1e-12);
        assert!((168.0_f64 / 12.0 - 14.0).abs() < 1e-12);
        // The fan-out of the limits: 3% and 95%.
        assert!((1.0 - 0.99_f64.powi(3) - 0.0297).abs() < 1e-4);
        assert!((1.0 - 0.99_f64.powi(300) - 0.951).abs() < 1e-3);
        // The serving lesson's 99th percentile at 30 a second: 230 ms.
        assert!((100.0_f64.ln() / 20.0 * 1000.0 - 230.26).abs() < 0.01);
    }

    #[test]
    fn the_tails_have_their_means_and_their_tails() {
        let t: Vec<Tail> = (0..3).map(|d| Tail::with(d, 200)).collect();
        for (d, want) in T_MEANS.iter().enumerate() {
            assert!((t[d].mean() - want).abs() < 1e-9, "{d}");
        }
        // Steady and queueing keep the objective, stalls breaks it.
        assert!(!t[0].breaks() && !t[1].breaks() && t[2].breaks());
        assert!(t[2].over() > 0.02 && t[2].over() < 0.03, "{}", t[2].over());
        assert!(t[2].median() < t[1].median() && t[1].median() < t[0].median());
        assert!(t[2].p99() > 400.0, "{}", t[2].p99());
        assert!(t[0].p99() < 120.0 && t[1].p99() < 200.0);
        assert!(t[2].lowest_mean() && !t[0].lowest_mean());
        let mut f = Tail::new(&fig("crep-tail"));
        let goal = "limit=200&breaks=1&lowest_mean=1";
        assert!(!f.reached(goal));
        choose(&mut f, "dist", 2);
        assert!(f.reached(goal));
        assert!(f.readout().contains("breaks"));
        let svg = f.draw();
        assert!(svg.contains("limit 200 ms") && svg.contains("p99"));
        set(&mut f, "limit", 1000.0);
        assert_eq!(f.limit, 400);
    }

    #[test]
    fn the_runs_separate_as_the_rule_says_roughly() {
        let start = Runs::new(&fig("crep-runs"));
        assert_eq!(
            (start.diff, start.spread, start.runs, start.session),
            (2, 1, 5, 0)
        );
        // Session 1 separates from 16, the rule's number.
        assert_eq!(Runs::with(2, 1, 5, 0).fewest(), Some(16));
        let others: Vec<Option<u32>> = (1..4).map(|s| Runs::with(2, 1, 5, s).fewest()).collect();
        assert_eq!(others, [Some(11), Some(20), Some(14)]);
        // Three runs of the same program look apart; thirty do not.
        let three = Runs::with(0, 1, 3, 0);
        assert!(three.separated());
        assert!(!Runs::with(0, 1, 30, 0).separated());
        // With Student's 4.30 in place of 2, they overlap.
        let (a, b) = (three.a(), three.b());
        assert!((a.0 - b.0).abs() < (a.2 + b.2) * t_three() / 2.0);
        // The goals, by acting.
        let lesson = report();
        let (mut f, g) = goal(&lesson, "fewest");
        assert!(!f.reached(&g));
        set(f.as_mut(), "runs", 16.0);
        assert!(f.reached(&g));
        set(f.as_mut(), "runs", 15.0);
        assert!(!f.reached(&g));
        let (mut f, g) = goal(&lesson, "fluke");
        assert!(!f.reached(&g));
        choose(f.as_mut(), "diff", 0);
        set(f.as_mut(), "runs", 3.0);
        assert!(f.reached(&g));
        assert!(f.draw().contains("stand apart"));
        set(f.as_mut(), "runs", 30.0);
        assert!(!f.reached(&g));
        assert!(f.readout().contains("overlap"));
    }

    #[test]
    fn the_axis_doubles_when_cut_at_32_2() {
        let lesson = report();
        let (mut f, g) = goal(&lesson, "doubling");
        assert!(!f.reached(&g));
        choose(f.as_mut(), "view", 1);
        set(f.as_mut(), "cut", 32.2);
        assert!(f.reached(&g));
        set(f.as_mut(), "cut", 32.0);
        assert!(!f.reached(&g));
        let mut a = Axis::new(&fig("crep-axis"));
        assert!((a.looks() - JOB_ONE / JOB_AFTER).abs() < 1e-12 && a.honest());
        choose(&mut a, "view", 1);
        assert!(!a.honest());
        press(&mut a, "said");
        assert!(a.honest() && a.draw().contains("axis cut"));
        choose(&mut a, "view", 2);
        let log = (3.5_f64).ln() / (3.36_f64).ln();
        assert!((a.looks() - log).abs() < 1e-12 && !a.honest());
    }

    #[test]
    fn the_claims_need_two_narrowed_and_none_struck() {
        let lesson = report();
        let (mut f, g) = goal(&lesson, "claims");
        assert!(!f.reached(&g));
        for (c, m) in [(0, 0), (1, 2), (2, 3), (3, 4), (4, 5)] {
            hit(f.as_mut(), &format!("claim:{c}"));
            hit(f.as_mut(), &format!("measure:{m}"));
        }
        assert!(f.reached("supported=3&narrower=2&unsupported=0"));
        assert!(!f.reached(&g));
        assert!(f.readout().contains("narrower: not at the peak"));
        assert!(f.readout().contains("narrower: not at more machines"));
        // Striking the two out reaches no unsupported claim, but not the goal.
        let mut struck = Claims::new(&fig("crep-claims"));
        for (c, m) in [(0, 0), (3, 4), (4, 5)] {
            hit(&mut struck, &format!("claim:{c}"));
            hit(&mut struck, &format!("measure:{m}"));
        }
        for c in [1, 2] {
            hit(&mut struck, &format!("claim:{c}"));
            press(&mut struck, "strike");
        }
        assert!(struck.reached("unsupported=0&narrower=0"));
        assert!(!struck.reached(&g));
        // Narrowing the two reaches it.
        for c in [1, 2] {
            hit(f.as_mut(), &format!("claim:{c}"));
            press(f.as_mut(), "narrow");
        }
        assert!(f.reached(&g));
        // The closed-loop test supports nothing.
        let mut closed = Claims::new(&fig("crep-claims"));
        hit(&mut closed, "measure:1");
        assert_eq!(closed.status(0), Status::Unsupported);
        // Narrowing latency too spoils the goal.
        hit(f.as_mut(), "claim:0");
        press(f.as_mut(), "narrow");
        assert!(!f.reached(&g));
        assert!(f.draw().contains("Claims"));
        press(f.as_mut(), "reset");
        assert!(f.reached("unsupported=5"));
    }
}
