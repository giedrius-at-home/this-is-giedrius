//! Lesson 1: latency, throughput and the percentiles that matter.
//!
//! Its figures: 1 000 latencies from a model with a slow share and a slow
//! factor, as a histogram with its mean and percentiles; the share of
//! pages that meet a target when each needs n calls, by formula and by a
//! simulation; two replicas' latencies, the average of their p99s against
//! the p99 of all their requests, exact and from fixed or log-linear
//! buckets; and one server stepped request by request, its waits beside
//! the M/M/1 and M/D/1 formulas.
//!
//! Sources, all read on 9 December 2026: Dean and Barroso, "The Tail at
//! Scale", Communications of the ACM 56(2), February 2013 (the example
//! and Table 1); Prometheus 3.16.0, `promql/quantile.go` (how
//! `histogram_quantile` estimates from classic buckets), with the page
//! "Histograms and summaries"; client_golang v1.23.2,
//! `prometheus/histogram.go` (`DefBuckets`); HdrHistogram 2.2.2 (Java),
//! its README and `Histogram.java`; vLLM v0.34.0, `vllm/v1/metrics/loggers.py`
//! (metric names), `vllm/benchmarks/serve.py` (TPOT, ITL and goodput) and
//! its quickstart and `vllm bench serve` pages; Google's "Site Reliability
//! Engineering", chapter "Service Level Objectives"; Little, Operations
//! Research 9(3), 1961; DistServe (Zhong and others, OSDI 2024). The
//! queueing formulas are the textbook M/M/1 and Pollaczek-Khinchine
//! results, checked by the simulation run here.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![latency()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "lat-hist" => Box::new(Hist::new(spec)),
        "lat-fan" => Box::new(Fan::new(spec)),
        "lat-merge" => Box::new(Merge::new(spec)),
        "lat-queue" => Box::new(Queue::new(spec)),
        _ => return None,
    })
}

/// The core of `lat.rs`, built with rustc 1.99.1 `-O` and run on the
/// server; `Rng` is the SplitMix64 generator of this file.
const PROGRAM: &str = r#"/// The value at rank ⌈q·n⌉ of the sorted times (the nearest-rank percentile).
fn pct(sorted: &[f64], q: f64) -> f64 {
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Time in the system of `n` requests at utilisation `rho`; s = 1.
fn simulate(rho: f64, constant: bool, n: usize, seed: u64) -> Vec<f64> {
    let mut rng = Rng(seed);
    let mut times = Vec::with_capacity(n);
    let mut wait: f64 = 0.0; // the wait of the request that just arrived
    for _ in 0..n {
        let service = if constant { 1.0 } else { rng.exp(1.0) };
        times.push(wait + service);
        let gap = rng.exp(1.0 / rho); // until the next arrival
        wait = (wait + service - gap).max(0.0); // Lindley's recursion
    }
    times
}"#;

/// What `lat.rs` printed.
const RUN: &str = "1000000 requests a run, s = 1, seed 42; T = wait + service, in units of s
M/M/1   rho   mean T  (formula)    p50 T  (formula)    p99 T  (formula)
       0.50     2.00       2.00     1.38       1.39     9.29       9.21
       0.80     5.00       5.00     3.45       3.47    23.43      23.03
       0.90     9.94      10.00     6.86       6.93    44.67      46.05
       0.95    20.21      20.00    13.78      13.86    93.22      92.10
M/D/1   rho   mean T  (formula)    p50 T  (formula)    p99 T  (formula)
       0.50     1.50       1.50     1.00          -     4.32          -
       0.80     3.00       3.00     2.27          -    11.61          -
       0.90     5.51       5.50     3.98          -    24.31          -
       0.95    10.68      10.50     7.34          -    52.96          -";

/// What `merge.rs` printed: the default state of `lat-merge`.
const MERGE_RUN: &str = "replica A: 1000 requests, p99 74.1 ms
replica B: 100 requests, p99 574.6 ms
average of the two p99s:     324.3 ms
p99 of all 1100 requests:    509.6 ms
requests slower than the average: 48 of 1100 (4.4%)";

/// The core of `merge.rs`.
const MERGE_PROGRAM: &str = r#"/// A latency in ms: 25 to 75, most of them near the low end.
fn fast(u: f64) -> f64 {
    25.0 + 30.0 * u + 20.0 * u.powi(4)
}

fn replica(n: usize, factor: f64, seed: u64) -> Vec<f64> {
    let mut rng = Rng(seed);
    let mut t: Vec<f64> = (0..n).map(|_| fast(rng.next()) * factor).collect();
    t.sort_by(f64::total_cmp);
    t
}

fn main() {
    let a = replica(1000, 1.0, 1);
    let b = replica(100, 8.0, 2);
    let mut all: Vec<f64> = a.iter().chain(&b).copied().collect();
    all.sort_by(f64::total_cmp);
    // ...prints p99 of a, of b, their average, p99 of all, and how many
    // requests were slower than the average
}"#;

/// The help desk of the examples: the bucket question's cumulative counts
/// (≤ 0.25 s and ≤ 0.5 s) of 1 000 requests.
const BUCKET_LOW: f64 = 970.0;
const BUCKET_HIGH: f64 = 995.0;
/// The M/D/1 question: seconds of service and the utilisation.
const MD_S: f64 = 0.8;
const MD_RHO: f64 = 0.75;
/// The Little question: answers being generated, and finished a second.
const LITTLE_L: f64 = 24.0;
const LITTLE_RATE: f64 = 2.0;
/// The end-to-end question: TTFT in s, ITL in s, output tokens.
const E2E_TTFT: f64 = 0.5;
const E2E_ITL: f64 = 0.04;
const E2E_TOKENS: f64 = 250.0;
/// The goodput question: requests a second and the share that met the
/// objectives, for two configurations.
const GOOD_A: (f64, f64) = (10.0, 0.70);
const GOOD_B: (f64, f64) = (8.0, 0.95);

/// Mean time in an M/G/1 system, in units of s, for utilisation `rho` and
/// squared coefficient of variation `c2` of the service time.
pub fn pk_time(rho: f64, c2: f64) -> f64 {
    1.0 + rho / (1.0 - rho) * (1.0 + c2) / 2.0
}

/// The `p`-th quantile (0 to 1) of the M/M/1 time in system, in units of s.
pub fn mm1_quantile(rho: f64, p: f64) -> f64 {
    -(1.0 - p).ln() / (1.0 - rho)
}

/// Prometheus's estimate of the `q` quantile from classic buckets:
/// `bounds` are the upper bounds (the last one +Inf) and `counts` the
/// cumulative counts, as `BucketQuantile` in Prometheus 3.16.0.
pub fn bucket_quantile(q: f64, bounds: &[f64], counts: &[f64]) -> f64 {
    let n = bounds.len();
    let total = counts[n - 1];
    let mut rank = q * total;
    let b = (0..n - 1).find(|i| counts[*i] >= rank).unwrap_or(n - 1);
    if b == n - 1 {
        return bounds[n - 2];
    }
    let (mut start, end, mut count) = (0.0, bounds[b], counts[b]);
    if b > 0 {
        start = bounds[b - 1];
        count -= counts[b - 1];
        rank -= counts[b - 1];
    }
    start + (end - start) * rank / count
}

#[allow(clippy::too_many_lines)]
fn latency() -> Lesson {
    let tail = Hist::new(&fig("lat-hist").set("slow", 1.5).set("factor", 45));
    let ts = tail.stats();
    let start = Hist::new(&fig("lat-hist")).stats();
    let fan_q = 0.99_f64.powf(1.0 / 30.0);
    let merge_off = Merge::new(&fig("lat-merge").set("b", 10).set("factor", 10)).numbers();
    let bucket = bucket_quantile(
        0.99,
        &[0.25, 0.5, f64::INFINITY],
        &[BUCKET_LOW, BUCKET_HIGH, 1000.0],
    );
    let md = MD_S * pk_time(MD_RHO, 0.0);
    let mm = MD_S * pk_time(MD_RHO, 1.0);
    let little = LITTLE_L / LITTLE_RATE;
    let e2e = E2E_TTFT + (E2E_TOKENS - 1.0) * E2E_ITL;
    let (good_a, good_b) = (GOOD_A.0 * GOOD_A.1, GOOD_B.0 * GOOD_B.1);
    let knee = |rho: f64| {
        format!(
            "{:>5}   {:>9}   {:>9}   {:>11}   {:>9}",
            tidy(rho, 2),
            tidy(pk_time(rho, 1.0), 2),
            tidy(pk_time(rho, 0.0), 2),
            tidy(mm1_quantile(rho, 0.99), 1),
            tidy(rho / (1.0 - rho), 2),
        )
    };
    Lesson::new("serving", "latency", "Latency, throughput and the percentiles that matter", 25)
    .summary("Read a latency distribution and say what its percentiles promise and how many requests they need, combine measurements through histograms and never by averaging percentiles, predict waiting from utilisation with the M/M/1 and M/D/1 models and Little's law, and state a text-generation service's objectives in TTFT, inter-token latency and goodput.")
    .text(
        r#"
*Measuring without fooling yourself* ended on a service: nobody waits for the typical request, each user waits for their own, so latency is read in percentiles, and a request that fans out to many backends meets their tail. *Backpressure* added the queue: a stage near full capacity makes work wait, S ÷ (1 − ρ) on average. This course is about serving a model to many users at once, and its first lesson turns those two ideas into working tools: reading a latency distribution, combining measurements without breaking them, predicting where the waiting comes from, and naming the numbers a text-generation service is judged by.

The running example of the course is the help desk of a Dutch municipality, which answers residents' questions with a language model. Its numbers are this course's choices, not anyone's measurements: at the busiest hour of a weekday about 2 questions a second arrive, at night a handful an hour; a question is a prompt of about 400 tokens (the resident's text, the instructions and the passages retrieved for it) and an answer of about 250; one model serves it on a small pool of GPUs.

Two numbers describe such a service, and they pull apart.

- **Latency**: the time one request takes, from the moment it is sent until its answer is complete (or, for a stream, until its first token: more on that below).
- **Throughput**: the work done for all users together, in requests or tokens a second.

A server that is idle whenever a request arrives gives every request the best latency it can and wastes its capacity. A server that is never idle has the best throughput and makes every request wait. Batching, queues and autoscaling, the rest of this course, are ways of choosing a point between the two, so the first thing is to measure both properly.
"#,
    )
    .text(
        r#"
**Latency is a distribution.** An hour of the help desk is thousands of requests, each with its own time. The mean summarises them badly: a few very slow requests move it, and many fast ones hide them. Percentiles say what each part of the distribution promises. Precisely: sort the n times; the p-th percentile by the **nearest-rank** rule is the time at rank ⌈p/100 × n⌉. The p50 is the median; the p99 is the time that 99% of requests stay at or under; the p99.9, the time all but one in a thousand do. Monitoring systems interpolate between ranks or estimate from buckets, as you will see; for large n the methods agree closely, for small n they do not.

**How many requests make a percentile mean anything?** The p99.9 is decided by the requests beyond it, and on average there are only n × 0.001 of them. Among 1 000 requests it is the time at rank 999, the second slowest: one request decides it, and the next thousand give another value. Among a million it is the 1 001st-slowest, with 1 000 others behind it, and steady from hour to hour. The count beyond a percentile varies like a count of rare events, by about its square root: with 10 requests beyond it the count is uncertain by about a third, with 100 by about a tenth. So an estimate of the p-th percentile needs n ≥ k ÷ (1 − p/100) requests for k of them in the tail, and k should be some tens.
"#,
    )
    .figure(
        fig("lat-hist"),
        "1 000 request latencies from a model: most take 25 to 75 ms, bunched at the low end; a share you set is slower by a factor you set. The bars are a histogram on a log scale of time, their heights the square root of the count so that a few slow requests still show. The lines mark the mean and the percentiles, all computed from the 1 000 values by the nearest-rank rule.",
    )
    .goal(
        "tail",
        "Make a set whose mean is under 100 ms while its p99 is over a second.",
        fig("lat-hist"),
        "mean100=1&p99s=1",
        &format!(
            "Two conditions, and both sliders matter. A p99 over a second needs the request at rank 990 to be a slow one, so more than 1% of the 1 000 must be slow (11 or more), and the slow request at rank 990 must pass 1 000 ms. The surest way is a factor of 41 or more, where even the fastest possible slow request, 25 ms × the factor, is over; with a larger slow share a smaller factor also works, because rank 990 then falls on a slower one of them. The mean is then about {} ms × (1 + share × (factor − 1)). With 1.5% slow at 45 times: mean {} ms, p50 {} ms, p99 {} ms.

A dashboard that shows the mean says the service is fine. One question in 67 waits over a second. As it started, with no slow requests, the mean was {} ms and the p99 {} ms: the mean moved by less than a factor of two while the p99 grew more than tenfold.",
            tidy(start.mean, 0),
            tidy(ts.mean, 0),
            tidy(ts.p50, 0),
            grouped(ts.p99.round() as u128),
            tidy(start.mean, 0),
            tidy(start.p99, 0),
        ),
    )
    .hint("Put a slow request at rank 990 (more than 1% slow), then raise the factor until that request passes 1 000 ms.")
    .number(
        "samples",
        "You want the help desk's p99.9 latency to rest on about 10 requests beyond it, so that it is steady enough to raise an alarm on. How many requests must the window hold?",
        10_000.0,
        "requests",
        "n = k ÷ (1 − p/100) = 10 ÷ 0.001 = 10 000. A p99.9 is the time beyond which one request in a thousand lies, so to have ten of them you need ten thousand.

At the help desk's peak of 2 questions a second, 10 000 questions take 83 minutes, and a quiet night hour holds far fewer. So an objective on the p99.9 over five minutes, 600 questions at the peak, is not a measurement: its value is decided by the slowest one or two requests of each window. Either measure the p99.9 over a day, or set the five-minute objective on a p95 or p99, which have 30 or 6 requests beyond them in those 600.",
    )
    .hint("A share of 1 − p/100 = 0.001 lies beyond the p99.9. How many requests give 10 there?")
    .text(
        r#"
**The tail grows with fan-out.** *Measuring without fooling yourself* worked out that a request which waits for n independent calls, each slow 1% of the time, meets a slow call with probability 1 − 0.99ⁿ. Dean and Barroso's own example, in "The Tail at Scale" (Communications of the ACM 56(2), February 2013): "consider a system where each server typically responds in 10ms but with a 99th-percentile latency of one second. If a user request is handled on just one such server, one user request in 100 will be slow (one second)." And: "If a user request must collect responses from 100 such servers in parallel, then 63% of user requests will take more than one second." Their Table 1 is measured, at the root of a real Google service that fans out to a very large number of leaf servers:

```
                                  p50     p95     p99
one random leaf finishes          1 ms    5 ms   10 ms
95% of all leaf requests finish  12 ms   32 ms   70 ms
100% of all leaf requests finish 40 ms   87 ms  140 ms
```

In their words, "waiting for the slowest 5% of the requests to complete is responsible for half of the total 99%-percentile latency."

For design, turn the formula round. A page that needs n calls, with the objective that 99% of pages meet a time, needs every call to meet its own target with probability q, where qⁿ ≥ 0.99, so q ≥ 0.99^(1/n): each call's target sits at a higher percentile than the page's. At the help desk, one answer may need a search over several shards of the municipality's documents, a call to the model and a check of the output; an agent that calls tools does the same many times over.
"#,
    )
    .figure(
        fig("lat-fan").set("calls", 30),
        "A page that waits for all of its calls. Each call meets its own target at the percentile you choose, so it misses with probability 1 − q, independently of the others. The curve is the share of pages that miss, 1 − qⁿ, on a log scale against the calls a page; the faint curves are the other percentiles. The count is a simulation of 1 000 pages with a fixed generator, so it is a sample of the formula.",
    )
    .goal(
        "fan30",
        "A page makes 30 calls. Find the loosest per-call percentile at which 99% of pages still meet their target.",
        fig("lat-fan").set("calls", 30),
        "calls=30&best=1",
        &format!(
            "q ≥ 0.99^(1/30) = {}, so each call must meet its target at its p99.97: 0.9997³⁰ = {} of pages meet theirs. One step looser, p99.95, gives 0.9995³⁰ = {}, short of 99%.

The tempting answer is p99, the page's own percentile: with 30 calls at p99, {} of pages meet the target, so the page's p99 lies beyond every call's p99. In time, a p99.97 means each backend's target must hold for all but 3 calls in 10 000, and measuring that needs the tens of thousands of calls of the last question.",
            tidy(fan_q, 6),
            pct(0.9997_f64.powi(30)),
            pct(0.9995_f64.powi(30)),
            pct(0.99_f64.powi(30)),
        ),
    )
    .hint("Solve qⁿ = 0.99 for q with n = 30, then pick the first percentile at or above it.")
    .text(&format!(
        r#"
**Percentiles do not add up.** Two replicas serve the help desk. Each reports its own p99; the dashboard shows their average. The average of two percentiles is not a percentile of anything. Run here, with the latencies of each replica drawn from a seed (the generator is SplitMix64), and so the same on every machine:

```rust
{MERGE_PROGRAM}
```

```
{MERGE_RUN}
```

Replica B served a tenth as many requests as A, eight times slower. The average of the p99s says 324.3 ms; 48 of the 1 100 requests, 4.4%, were slower than that, so it is a p95.6 dressed as a p99. The true p99 of all requests is 509.6 ms. The same goes for time: the p99 of an hour is not the mean of sixty one-minute p99s, because a quiet minute's p99 rests on a few requests and counts as much as a busy one's. Prometheus's page "Histograms and summaries" says of quantiles computed in each process: "averaging the quantiles yields statistically nonsensical values."
"#
    ))
    .text(
        r#"
**Histograms can be merged.** Counts in the same buckets add, across replicas and across minutes; percentiles are then estimated from the merged counts. Two kinds of bucket:

- **Fixed buckets**, as in a Prometheus histogram. Each bucket counts the observations at or under its bound, labelled `le` ("less or equal"): the buckets are cumulative. Go's client library (client_golang v1.23.2) has `DefBuckets`, "tailored to broadly measure the response time (in seconds) of a network service": `.005, .01, .025, .05, .1, .25, .5, 1, 2.5, 5, 10`, and +Inf. `histogram_quantile` (Prometheus 3.16.0, `promql/quantile.go`) finds the bucket where the rank q × n falls and interpolates linearly inside it, assuming the observations are spread evenly there; a lowest bucket starts at 0, and a rank in the +Inf bucket returns the bound of the bucket below it. So the error is up to the width of the bucket: a p99 in the bucket from 250 to 500 ms is known only to lie in it.
- **Log-linear buckets**, as in HdrHistogram. Buckets double in width at every power of two and are divided evenly inside, so the error is a share of the value, the same at 30 ms as at 30 s. Its precision is given as significant digits, "a non-negative integer between 0 and 5" (`Histogram.java`, HdrHistogram 2.2.2). Its README's example tracks 1 µs to an hour at 3 digits, "maintaining a value resolution of 1 microsecond up to 1 millisecond, a resolution of 1 millisecond (or better) up to one second, and a resolution of 1 second (or better) up to 1,000 seconds", in "a fixed, unchanging memory footprint of around 185KB". And "Histogram objects are additive": one per thread, merged for the report.
"#,
    )
    .figure(
        fig("lat-merge"),
        "Replica A serves 1 000 requests of 25 to 75 ms; replica B serves the number you set, slower by the factor you set (as it starts, the run above). Each row is a histogram, log scale of time, square-root heights; the solid lines are each row's own p99, the dashed one the average of A's and B's. Under Buckets, the p99 of all requests is also estimated from fixed buckets (client_golang's defaults, interpolated as Prometheus does) or from log-linear ones (a model in the manner of HdrHistogram at 2 significant digits: 128 steps to every doubling above 256 µs, each reported by its upper edge).",
    )
    .goal(
        "merge",
        "Make the average of the two replicas' p99s wrong by a factor of two or more against the p99 of all their requests.",
        fig("lat-merge"),
        "off2=1",
        &format!(
            "Give replica B 10 requests, the fewest. With B 10 times slower, B's p99 is its slowest request, {} ms (among 10 requests the rank ⌈0.99 × 10⌉ is the 10th), and A's is {} ms, so the average is {} ms. All 1 010 requests together have their p99 at rank 1 000, and only B's 10 requests lie beyond it: the p99 of all is A's slowest, {} ms. The average is {} times too high.

That is the quiet replica: a percentile computed on few requests is ruled by its slowest one or two, and averaging gives it the same weight as a busy replica's. The other way, a slow replica with much of the traffic pulls the true p99 above the average, as in the run. Merging histograms gets both right, because every request counts once.",
            tidy(merge_off.pb, 1),
            tidy(merge_off.pa, 1),
            tidy(merge_off.avg, 1),
            tidy(merge_off.all, 1),
            sig(merge_off.avg / merge_off.all),
        ),
    )
    .hint("A percentile computed on very few requests is set by the slowest of them. Which slider makes B's percentile rest on few?")
    .number(
        "bucket",
        &format!(
            "A Prometheus histogram with the default buckets has counted 1 000 requests: {} at or under 0.25 s and {} at or under 0.5 s. What does `histogram_quantile(0.99, ...)` return, in ms?",
            tidy(BUCKET_LOW, 0),
            tidy(BUCKET_HIGH, 0),
        ),
        (bucket * 1000.0).round(),
        "ms",
        &format!(
            "The rank is 0.99 × 1 000 = 990. It falls in the bucket from 0.25 to 0.5 s, which holds {} − {} = {} requests, at the {}th of them. Interpolating linearly: 0.25 + 0.25 × {} ÷ {} = {} s, so {} ms.

The true p99 could be anywhere from 250 to 500 ms: the estimate assumes the 25 requests are spread evenly across the bucket, and the histogram cannot know. If the objective is 'p99 under 300 ms', these buckets cannot tell you whether it was met; put a bucket boundary at the objective itself, and the count at or under 0.3 s answers the question exactly.",
            tidy(BUCKET_HIGH, 0),
            tidy(BUCKET_LOW, 0),
            tidy(BUCKET_HIGH - BUCKET_LOW, 0),
            tidy(990.0 - BUCKET_LOW, 0),
            tidy(990.0 - BUCKET_LOW, 0),
            tidy(BUCKET_HIGH - BUCKET_LOW, 0),
            tidy(bucket, 2),
            tidy(bucket * 1000.0, 0),
        ),
    )
    .hint("Subtract the count below the bucket from the rank, then go that share of the way across the bucket.")
    .text(&format!(
        r#"
**Where the time comes from.** A request's latency is its **service time**, the work done for it, plus its **waiting time**, spent behind others. Only the first is about the model; the second is about the traffic. The **utilisation** ρ = λ × s, arrivals a second times seconds of service each, is the share of time the server is busy: at the help desk's 2 questions a second, a replica that takes 0.4 s a question is 80% busy.

*Backpressure* gave the M/M/1 means and the M/D/1 halving. Here is where they come from, which also says what changes them. For one server with Poisson arrivals and service times of *any* distribution (the M/G/1 queue), the **Pollaczek-Khinchine formula** gives the mean wait:

```
Wq = λ × E[S²] ÷ (2 × (1 − ρ))
```

Write E[S²] = s² × (1 + C²), with C the coefficient of variation of the service times (standard deviation ÷ mean), and λ = ρ ÷ s:

```
Wq = s × ρ ÷ (1 − ρ) × (1 + C²) ÷ 2
```

Exponential service has C = 1, so Wq = s × ρ ÷ (1 − ρ): M/M/1. Constant service has C = 0, so Wq = s × ρ ÷ (2 × (1 − ρ)): M/D/1 waits half as long. The factor ρ ÷ (1 − ρ) is the traffic, the factor (1 + C²) ÷ 2 the variability of the work. For M/M/1 the whole distribution is known: the time in the system is exponential with mean W = s ÷ (1 − ρ), so its p-th percentile is −ln(1 − p) × W, and the p99 is ln 100 × W, 4.6 times the mean. In multiples of s:

```
    ρ   M/M/1 W   M/D/1 W   M/M/1 p99 T   ρ ÷ (1 − ρ)
{}
{}
{}
{}
```

Two lessons. The knee: from 0.90 to 0.95, five points of load, the mean and the p99 both double. And the tail follows the mean: anything that cuts the waiting cuts the p99 in proportion. A model on a GPU is nearer the constant case than the exponential one: a forward pass over a batch of a given shape does the same arithmetic every time (the GPU course shows why its time hardly varies). What varies is how many passes a request needs, the length of its answer; so its service time varies with its tokens, and M/D/1 is the floor of the wait, not the forecast.
"#,
        knee(0.5),
        knee(0.8),
        knee(0.9),
        knee(0.95),
    ))
    .text(&format!(
        r#"
**The formulas, checked by simulation.** One server, first come first served, arrivals and service times drawn from a seed. Each request waits what the one before it left, less the gap until it arrived (Lindley's recursion); a million requests a run:

```rust
{PROGRAM}
```

Built with `rustc -O` (1.99.1) and run on the server; these numbers come from the seed, not from the clock. The listing leaves out the generator and `main`; every row starts again from seed 42, and with that another machine prints the same table, barring a last-digit difference in its `ln`:

```
{RUN}
```

The means agree with the formulas within 1% at 0.5 and 0.8, and drift by up to {} at 0.95; the M/M/1 p99 at 0.90 came out 3% under its formula. Near full the queue swings slowly between long and empty, and a million requests hold fewer independent swings than they seem to. M/D/1 has no short formula for its percentiles, so the simulation gives them: its p99 at 0.95 came out at 53 service times in this run, and between about 41 and 51 with twelve other seeds, about half of M/M/1's 92.
"#,
        pct((10.68 - 10.5) / 10.5),
    ))
    .figure(
        fig("lat-queue").set("model", "det"),
        "One server whose mean service time is 100 ms, with requests arriving at random (a Poisson process) at the utilisation you set. The bars are the ten requests last shown: the shaded part waiting, the filled part being served. Next arrival steps one request on. The numbers above are the formula's and those of 20 000 requests simulated with a fixed generator; with service that varies, the times are exponential, otherwise always 100 ms.",
    )
    .goal(
        "evenwait",
        "With constant service times, find the utilisation at which a request waits, on average, as long as it is served.",
        fig("lat-queue").set("model", "det"),
        "model=det&even=1",
        &format!(
            "ρ ÷ (2 × (1 − ρ)) = 1 gives ρ = 2/3, so 0.67: the formula's mean wait there is {} ms against 100 ms of service. With service times that vary, the same happens at ρ = 0.5, where ρ ÷ (1 − ρ) = 1: constant service lets the server run 17 points busier for the same wait.

Watch the bars as you step: even at 0.67 most requests wait little or nothing, and a few wait several service times, behind a bunch of arrivals. The mean wait is made of those few.",
            tidy(100.0 * 0.67 / (2.0 * 0.33), 0),
        ),
    )
    .hint("Set the mean wait from the M/D/1 formula equal to s and solve for ρ.")
    .about(
        "md1",
        &format!(
            "A replica of the help desk takes {} s for each question, always the same, and is {}% busy, with questions arriving at random. What is the mean time a question spends in the system, in seconds?",
            tidy(MD_S, 1),
            tidy(MD_RHO * 100.0, 0),
        ),
        md,
        0.01,
        "s",
        &format!(
            "M/D/1: Wq = s × ρ ÷ (2 × (1 − ρ)) = {} × {} ÷ {} = {} s of waiting, plus {} s of service: {} s.

With exponential service times the wait would double, to {} s, and the time in system be {} s. The number that matters for the design is in neither: at 75% the help desk has headroom, but the step to 90% would make the M/D/1 time {} s, more than twice as long, for 20% more questions.",
            tidy(MD_S, 1),
            tidy(MD_RHO, 2),
            tidy(2.0 * (1.0 - MD_RHO), 1),
            tidy(md - MD_S, 2),
            tidy(MD_S, 1),
            tidy(md, 2),
            tidy(mm - MD_S, 2),
            tidy(mm, 2),
            tidy(MD_S * pk_time(0.9, 0.0), 2),
        ),
    )
    .hint("Constant service: Wq = s × ρ ÷ (2(1 − ρ)). Then add s.")
    .text(
        r#"
**Little's law.** In any system in a steady state, whatever its arrivals, service and order, the mean number inside equals the arrival rate times the mean time inside: **L = λ × W** (John Little proved it in general in *Operations Research* 9(3), 1961). It turns two easy numbers into a hard one. vLLM, for example, exports the gauges `vllm:num_requests_running` ("Number of requests in model execution batches") and `vllm:num_requests_waiting` (v0.34.0, `vllm/v1/metrics/loggers.py`): with the rate of finished requests, they give the mean time a request spends inside without timing one. And the other way round: at 2 questions a second and about 12 s each, 24 answers are being generated at once on average. That is the batch the next lesson must fit.

**The numbers of a text-generation service.** An answer arrives as a stream of tokens, and one latency becomes several:

- **Time to first token (TTFT)**: from the request's arrival to its first output token. It holds the waiting and the processing of the whole prompt.
- **Inter-token latency (ITL)**: the gap between two consecutive output tokens. vLLM's benchmark reports it as every gap of every request; its **time per output token** (TPOT) is a mean per request, (end-to-end − TTFT) ÷ (output tokens − 1) (`vllm/benchmarks/serve.py`, v0.34.0).
- **End-to-end time** = TTFT + (n − 1) × mean ITL, for n output tokens.
- **Tokens a second**: per request, 1 ÷ ITL; per server, summed over all requests running. A server can produce thousands of tokens a second in all while each user sees a few tens.

vLLM's histograms of these are `vllm:time_to_first_token_seconds`, `vllm:inter_token_latency_seconds`, `vllm:request_time_per_output_token_seconds`, `vllm:e2e_request_latency_seconds` and, for the waiting alone, `vllm:request_queue_time_seconds`. Which one a resident feels depends on how the answer is shown. In a stream, the TTFT is the wait before anything happens, and the ITL matters only if the text comes slower than it is read. An API that returns the whole answer at once makes the end-to-end time the only one that counts.
"#,
    )
    .number(
        "little",
        &format!(
            "Over a busy hour, the help desk's server shows {} requests running on average and none waiting, and it finishes {} requests a second. What is the mean time a request spends in the server, in seconds?",
            tidy(LITTLE_L, 0),
            tidy(LITTLE_RATE, 0),
        ),
        little,
        "s",
        &format!(
            "W = L ÷ λ = {} ÷ {} = {} s. In a steady state the rate of finishing equals the rate of arriving, so either can be λ.

Nothing here assumes Poisson arrivals or a distribution of service times: Little's law holds for the means of any system that is not growing. What it does not give is a percentile. Check the conditions: if the waiting gauge were climbing through the hour, the system would not be in a steady state, and L ÷ λ would describe nothing.",
            tidy(LITTLE_L, 0),
            tidy(LITTLE_RATE, 0),
            tidy(little, 0),
        ),
    )
    .about(
        "e2e",
        &format!(
            "An answer of {} tokens has a TTFT of {} s and a mean inter-token latency of {} ms. How long does the whole answer take, in seconds?",
            tidy(E2E_TOKENS, 0),
            tidy(E2E_TTFT, 1),
            tidy(E2E_ITL * 1000.0, 0),
        ),
        e2e,
        0.01,
        "s",
        &format!(
            "{} + ({} − 1) × {} = {} s. The first token comes with the TTFT; each of the other {} comes one gap later.

The tempting answer, {} s, counts one gap too many. The other lesson is in the proportions: the TTFT is {} of the answer's time, yet it is the part the resident watches an empty screen for. Halving the ITL saves {} s of the answer and halving the TTFT only {} s, yet the TTFT is the wait in front of an empty screen, the one a resident notices first.",
            tidy(E2E_TTFT, 1),
            tidy(E2E_TOKENS, 0),
            tidy(E2E_ITL, 2),
            tidy(e2e, 2),
            tidy(E2E_TOKENS - 1.0, 0),
            tidy(E2E_TTFT + E2E_TOKENS * E2E_ITL, 2),
            pct(E2E_TTFT / e2e),
            tidy((E2E_TOKENS - 1.0) * E2E_ITL / 2.0, 2),
            tidy(E2E_TTFT / 2.0, 2),
        ),
    )
    .text(
        r#"
**Objectives.** Google's book *Site Reliability Engineering*, in its chapter on service level objectives, separates three words. "An SLI is a service level indicator", a measure such as the TTFT; "An SLO is a service level objective: a target value or range of values for a service level that is measured by an SLI"; and "SLAs are service level agreements: an explicit or implicit contract with your users", with consequences when it is missed. An SLO on latency is a percentile over a window: "95% of questions on a working day get their first token within 1 s, over each calendar month". The 5% it allows is the **error budget**, a number of slow questions the month may spend: on a deploy, an experiment, a busy Monday. In the book's words, "An error budget is just an SLO for meeting other SLOs!" An SLA, the contract, is usually set looser than the internal SLO (the book advises a safety margin between the objective kept inside and the one advertised), so that the team learns of trouble before the customer has a claim.

**Goodput** is the throughput of requests that met their objectives. `vllm bench serve --goodput ttft:1000 tpot:50` counts a request as good if every named metric is at or under its value in milliseconds, and reports the good requests a second. DistServe (Zhong and others, OSDI 2024) states its aim as "the maximum rate that can be served within both TTFT and TPOT constraints on each GPU", at a target share of requests that meet them (90% in its examples); `vllm bench serve` counts good requests a second at the load you gave it, which is not the same number. Throughput rewards a server for finishing answers nobody waited for; goodput does not, and it is the number to optimise.

**Open and closed measurement**, in a paragraph, because *Load testing and capacity planning* owns it. A **closed** load test has N clients that each wait for an answer before sending the next question: when the server slows, the clients slow with it, the arrival rate falls, and the queue that real users would build never forms. An **open** test sends at a schedule, whatever the answers do, as residents do. Only an open test shows the knee. `vllm bench serve` is open with `--request-rate` (its default burstiness of 1 "follows Poisson process"); with `--max-concurrency` it caps the requests in flight, which closes the loop.
"#,
    )
    .task(
        r#"
Measure TTFT, ITL and goodput on laptopone (Linux, RTX 3050 Ti with 4 GB). vLLM v0.34.0 asks for an Nvidia GPU of compute capability 7.5 or higher, which laptoptwo's MX150 is not, and its quickstart lists Linux as the OS, so this is not for the Mac. The model is `HuggingFaceTB/SmolLM2-360M-Instruct`: 360 million parameters, small enough for 4 GB, Apache 2.0 and not gated, and English first, so it stands in for the help desk's model only as a load. In one terminal, from the quickstart:

```bash
uv venv --python 3.12 --seed
source .venv/bin/activate
uv pip install vllm --torch-backend=auto
vllm download-kernels
vllm serve HuggingFaceTB/SmolLM2-360M-Instruct
```

Allow time and disk for this. When the lab did it on laptopone over weak Wi-Fi (10 December 2026), the install took about 98 minutes, `vllm download-kernels` another 64, and the first `vllm serve` 21 minutes to download the weights; the virtual environment came to 19 GB. On a good connection it is the same bytes, faster.

When it listens on port 8000, in a second terminal, in the same folder:

```bash
source .venv/bin/activate
vllm bench serve --model HuggingFaceTB/SmolLM2-360M-Instruct \
  --dataset-name random --random-input-len 400 --random-output-len 250 \
  --num-prompts 500 --request-rate 2 --ignore-eos \
  --percentile-metrics ttft,tpot,itl,e2el --metric-percentiles 50,95,99 \
  --goodput ttft:1000 tpot:50
```

Run it again with `--request-rate 8`, 32 and `inf` (all at once). Write down for each the request throughput, the request goodput, and the p50 and p99 of TTFT and ITL. Find the rate at which the throughput stops growing and the TTFT p99 starts to climb: that is this machine's knee. Then add `--max-concurrency 8` at the highest rate and see which numbers the closed loop hides.
"#,
    )
    .choice(
        "goodput",
        &format!(
            "Two settings of the help desk's server, each under the same open load. Setting A finishes {} requests a second, {} of them within both the TTFT and the ITL objectives. Setting B finishes {} a second, {} within them. Which should you run?",
            tidy(GOOD_A.0, 0),
            pct(GOOD_A.1),
            tidy(GOOD_B.0, 0),
            pct(GOOD_B.1),
        ),
        &[
            "A: it has the higher throughput",
            "B: its goodput is higher",
            "Either: the difference is within noise",
            "A, and add a GPU to bring its slow requests in",
        ],
        1,
        &format!(
            "Goodput: A gives {} × {} = {} good requests a second, B {} × {} = {}. B serves more residents within the objectives, although it finishes fewer requests.

A's extra throughput is answers that came too late: the server spent GPU time on them and the users had given up or were annoyed. The usual cause is a server that takes more into its batch or its queue than it can serve in time, which raises throughput and the waiting together; the lessons on batching and on admission are about exactly that choice. Adding a GPU might help A, but it is a cost, and B meets the objectives with what you have.",
            tidy(GOOD_A.0, 0),
            tidy(GOOD_A.1, 2),
            tidy(good_a, 1),
            tidy(GOOD_B.0, 0),
            tidy(GOOD_B.1, 2),
            tidy(good_b, 1),
        ),
    )
    .text(
        r#"
**What you can do now**

- Say what a p50, p99 and p99.9 promise, and how many requests a window needs before one of them means anything.
- Set a per-call percentile for a page that fans out, from qⁿ ≥ the page's share.
- Refuse to average percentiles, merge histograms instead, and say what a bucket's width does to the estimate, fixed or log-linear.
- Split latency into service and waiting, compute the mean wait from ρ and the variability of the work (Pollaczek-Khinchine, M/M/1, M/D/1) and the M/M/1 p99, and find the knee.
- Use Little's law to turn concurrency and rate into time, or time and rate into concurrency.
- Name a text-generation service's metrics, TTFT, ITL, TPOT and end-to-end time, compute one from the others, and write an SLO and its error budget in them; optimise goodput, not throughput.

Next: Batching: static, dynamic, continuous.
"#,
    )
}

// What the figures share.

/// SplitMix64: the same numbers from the same seed, on every machine.
#[derive(Clone, Debug)]
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    /// An exponential draw with mean `mean`.
    fn exp(&mut self, mean: f64) -> f64 {
        -(1.0 - self.next()).ln() * mean
    }
}

/// A latency in ms: 25 to 75, most of them near the low end.
fn fast(u: f64) -> f64 {
    25.0 + 30.0 * u + 20.0 * u.powi(4)
}

/// The value at rank ⌈q·n⌉ of `sorted` (the nearest-rank percentile).
fn nearest(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// `n` latencies of a replica, `factor` times the fast ones, sorted.
fn replica(n: usize, factor: f64, seed: u64) -> Vec<f64> {
    let mut rng = Rng(seed);
    let mut t: Vec<f64> = (0..n).map(|_| fast(rng.next()) * factor).collect();
    t.sort_by(f64::total_cmp);
    t
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// `value` to at most `places` decimals, no trailing zeros, a true minus.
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

/// `value` to three significant digits.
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

/// A time in ms as it is read: "74.1 ms", "1 234 ms", "2.3 s".
fn ms(value: f64) -> String {
    if value >= 10_000.0 {
        format!("{} s", tidy(value / 1000.0, 1))
    } else if value >= 1000.0 {
        format!("{} ms", grouped(value.round() as u128))
    } else if value >= 100.0 {
        format!("{} ms", tidy(value, 0))
    } else {
        format!("{} ms", tidy(value, 1))
    }
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

const X0: f64 = 40.0;
const X1: f64 = 388.0;

/// The x of `ms` on a log axis from 10 ms to 10 s.
fn lx(ms: f64) -> f64 {
    let d = (ms.clamp(10.0, 10_000.0).log10() - 1.0) / 3.0;
    (X0 + (X1 - X0) * d).round()
}

/// The time axis under a log plot, at `y`.
fn time_axis(svg: &mut Svg, y: f64) {
    svg.line((X0, y), (X1, y), "lf-line");
    for (v, label) in [
        (10.0, "10 ms"),
        (100.0, "100 ms"),
        (1000.0, "1 s"),
        (10_000.0, "10 s"),
    ] {
        let x = lx(v);
        svg.line((x, y), (x, y + 4.0), "lf-line");
        let class = if v >= 10_000.0 {
            "lf-end lf-small"
        } else if v <= 10.0 {
            "lf-small"
        } else {
            "lf-mid lf-small"
        };
        let tx = if v <= 10.0 { x - 4.0 } else { x };
        svg.text((tx, y + 16.0), class, label);
    }
}

/// Bins of 1/12 of a decade from 10 ms to 10 s.
const BINS: usize = 36;

/// How many of `sorted` fall in each bin.
fn binned(sorted: &[f64]) -> [usize; BINS] {
    let mut bins = [0; BINS];
    for t in sorted {
        let d = (t.clamp(10.0, 9_999.0).log10() - 1.0) * 12.0;
        bins[(d as usize).min(BINS - 1)] += 1;
    }
    bins
}

/// A histogram's bars standing on `base`, at most `height` tall,
/// square-root heights against `top` requests.
fn bars(svg: &mut Svg, bins: &[usize; BINS], base: f64, height: f64, top: usize) {
    let w = (X1 - X0) / BINS as f64;
    for (i, c) in bins.iter().enumerate() {
        if *c == 0 {
            continue;
        }
        let h = ((*c as f64).sqrt() / (top.max(1) as f64).sqrt() * height).max(2.0);
        let x = X0 + w * i as f64;
        svg.rect((x + 0.5, base - h, w - 1.0, h), 0.0, "lf-c1");
    }
}

// A latency histogram with a slow share.

/// The latencies the histogram is made of.
const N_HIST: usize = 1000;

/// The numbers of a set of latencies, in ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub mean: f64,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
    pub p999: f64,
}

/// 1 000 latencies: fast ones, and a share slower by a factor.
#[derive(Clone, Debug)]
pub struct Hist {
    /// The slow share in tenths of a percent.
    slow: u32,
    factor: u32,
}

impl Hist {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            slow: stop(spec.number("slow", 0.0) * 10.0, 0, 100),
            factor: stop(spec.number("factor", 10.0), 1, 50),
        }
    }

    /// The latencies, sorted: the first `slow` of the draws are slow.
    pub fn times(&self) -> Vec<f64> {
        let mut rng = Rng(7);
        let slow = self.slow as usize;
        let mut t: Vec<f64> = (0..N_HIST)
            .map(|i| {
                let v = fast(rng.next());
                if i < slow {
                    v * f64::from(self.factor)
                } else {
                    v
                }
            })
            .collect();
        t.sort_by(f64::total_cmp);
        t
    }

    pub fn stats(&self) -> Stats {
        let t = self.times();
        Stats {
            mean: t.iter().sum::<f64>() / t.len() as f64,
            p50: nearest(&t, 0.50),
            p95: nearest(&t, 0.95),
            p99: nearest(&t, 0.99),
            p999: nearest(&t, 0.999),
        }
    }
}

impl Figure for Hist {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let t = self.times();
        let s = self.stats();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!("1 000 requests: mean {}, p50 {}", ms(s.mean), ms(s.p50)),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!("p95 {}, p99 {}, p99.9 {}", ms(s.p95), ms(s.p99), ms(s.p999)),
        );
        let bins = binned(&t);
        let top = bins.iter().copied().max().unwrap_or(1);
        bars(&mut svg, &bins, 250.0, 140.0, top);
        let marks = [
            (s.p50, "p50", 60.0, "lf-line lf-dash"),
            (s.mean, "mean", 74.0, "lf-accent-line lf-dash"),
            (s.p99, "p99", 88.0, "lf-bad-line"),
            (s.p999, "p99.9", 102.0, "lf-bad-line lf-dash"),
        ];
        for (v, tag, y, class) in marks {
            let x = lx(v);
            svg.line((x, y + 4.0), (x, 250.0), class);
            let place = if x > 340.0 {
                "lf-end lf-small"
            } else {
                "lf-small"
            };
            let tx = if x > 340.0 { x - 3.0 } else { x + 3.0 };
            svg.text((tx, y), place, tag);
        }
        time_axis(&mut svg, 250.0);
        svg.text(
            (8.0, 296.0),
            "lf-small lf-muted",
            "across: latency, log scale; up: requests, square-root scale",
        );
        svg.text(
            (8.0, 318.0),
            "lf-small",
            &format!(
                "slow: {}% of requests, {} times the fast ones",
                tidy(f64::from(self.slow) / 10.0, 1),
                self.factor
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "slow",
                "Slow share",
                (0.0, 10.0, 0.1),
                f64::from(self.slow) / 10.0,
                format!("{}%", tidy(f64::from(self.slow) / 10.0, 1)),
            ),
            slider(
                "factor",
                "Slow factor",
                (1.0, 50.0, 1.0),
                f64::from(self.factor),
                format!("{} times", self.factor),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("slow") {
            self.slow = stop(v * 10.0, 0, 100);
        }
        if let Some(v) = action.set("factor") {
            self.factor = stop(v, 1, 50);
        }
    }

    fn readout(&self) -> String {
        let s = self.stats();
        format!(
            "With {}% of 1 000 requests {} times slower, the mean is {}, the p50 {}, the p95 {}, the p99 {} and the p99.9 {}.",
            tidy(f64::from(self.slow) / 10.0, 1),
            self.factor,
            ms(s.mean),
            ms(s.p50),
            ms(s.p95),
            ms(s.p99),
            ms(s.p999)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let s = self.stats();
        all_wanted(goal, |key, want| match key {
            "mean100" => flag(want, s.mean < 100.0),
            "p99s" => flag(want, s.p99 > 1000.0),
            "slow" => is(want, f64::from(self.slow) / 10.0),
            _ => false,
        })
    }
}

// Fan-out: pages that wait for all of their calls.

/// The per-call percentiles to choose from.
const PCTS: [f64; 8] = [90.0, 95.0, 99.0, 99.5, 99.9, 99.95, 99.97, 99.99];
/// Pages simulated.
const PAGES: usize = 1000;

/// Calls a page, and the percentile each call meets.
#[derive(Clone, Debug)]
pub struct Fan {
    calls: u32,
    at: usize,
}

impl Fan {
    pub fn new(spec: &FigureSpec) -> Self {
        let p = spec.number("pct", 99.0);
        Self {
            calls: stop(spec.number("calls", 10.0), 1, 100),
            at: PCTS.iter().position(|q| *q >= p - 1e-9).unwrap_or(2),
        }
    }

    fn q(&self) -> f64 {
        PCTS[self.at] / 100.0
    }

    /// The share of pages whose calls all meet their target.
    pub fn meet(&self) -> f64 {
        self.q().powi(self.calls as i32)
    }

    /// Whether the chosen percentile is the loosest that gives 99%.
    pub fn best(&self) -> bool {
        let meets = |at: usize| (PCTS[at] / 100.0).powi(self.calls as i32) >= 0.99;
        meets(self.at) && (self.at == 0 || !meets(self.at - 1))
    }

    /// Of 1 000 simulated pages, how many met their target.
    pub fn simulated(&self) -> usize {
        let mut rng = Rng(5);
        let q = self.q();
        (0..PAGES)
            .filter(|_| {
                let mut ok = true;
                for _ in 0..self.calls {
                    ok &= rng.next() < q;
                }
                ok
            })
            .count()
    }

    /// The y of a share of pages that miss, on a log scale from 0.01% to 100%.
    fn y(miss: f64) -> f64 {
        let d = (miss.max(1e-4).log10() + 4.0) / 4.0;
        (250.0 - 180.0 * d).round()
    }

    fn x(calls: f64) -> f64 {
        (56.0 + (X1 - 56.0) * (calls - 1.0) / 99.0).round()
    }

    fn name(at: usize) -> String {
        format!("p{}", tidy(PCTS[at], 2))
    }
}

impl Figure for Fan {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let meet = self.meet();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} calls a page, each within its {}: {} of pages meet the target",
                self.calls,
                Self::name(self.at),
                pct(meet)
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "simulated: {} of 1 000 pages met it; {}",
                self.simulated(),
                if meet >= 0.99 {
                    "99% holds"
                } else {
                    "99% does not hold"
                }
            ),
        );
        svg.line((56.0, 250.0), (X1, 250.0), "lf-line");
        svg.line((56.0, 250.0), (56.0, 66.0), "lf-line");
        for (m, label) in [
            (1e-4, "0.01%"),
            (1e-3, "0.1%"),
            (1e-2, "1%"),
            (0.1, "10%"),
            (1.0, "100%"),
        ] {
            let y = Self::y(m);
            svg.line((52.0, y), (56.0, y), "lf-line");
            svg.text((50.0, y + 4.0), "lf-small lf-end", label);
        }
        for c in [1.0, 25.0, 50.0, 75.0, 100.0] {
            let x = Self::x(c);
            svg.line((x, 250.0), (x, 254.0), "lf-line");
            svg.text((x, 268.0), "lf-mid lf-small", &tidy(c, 0));
        }
        let y1 = Self::y(0.01);
        svg.line((56.0, y1), (X1, y1), "lf-bad-line lf-dash");
        svg.text((X1, y1 - 4.0), "lf-end lf-small lf-bad", "1% of pages miss");
        for (at, p) in PCTS.iter().enumerate() {
            let q = p / 100.0;
            let pts: Vec<String> = (1..=100)
                .map(|n| {
                    let miss = 1.0 - q.powi(n);
                    format!("{} {}", Self::x(f64::from(n)), Self::y(miss))
                })
                .collect();
            let class = if at == self.at {
                "lf-none lf-accent-line"
            } else {
                "lf-none lf-rule"
            };
            svg.path(&format!("M{}", pts.join(" L")), class);
        }
        let (mx, my) = (Self::x(f64::from(self.calls)), Self::y(1.0 - meet));
        svg.circle((mx, my), 5.0, "lf-on");
        svg.text(
            (8.0, 292.0),
            "lf-small lf-muted",
            "across: calls a page; up: pages that miss, log scale",
        );
        svg.text(
            (8.0, 314.0),
            "lf-small lf-muted",
            "accent: the chosen percentile; faint: the others",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "calls",
                "Calls a page",
                (1.0, 100.0, 1.0),
                f64::from(self.calls),
                format!("{} calls", self.calls),
            ),
            slider(
                "pct",
                "Each call within",
                (0.0, (PCTS.len() - 1) as f64, 1.0),
                self.at as f64,
                Self::name(self.at),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("calls") {
            self.calls = stop(v, 1, 100);
        }
        if let Some(v) = action.set("pct") {
            self.at = stop(v, 0, (PCTS.len() - 1) as u32) as usize;
        }
    }

    fn readout(&self) -> String {
        format!(
            "A page of {} calls, each within its {} with probability {}, meets its target with probability {}; {} of 1 000 simulated pages did.",
            self.calls,
            Self::name(self.at),
            pct(self.q()),
            pct(self.meet()),
            self.simulated()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "calls" => is(want, f64::from(self.calls)),
            "best" => flag(want, self.best()),
            "meet99" => flag(want, self.meet() >= 0.99),
            "pct" => is(want, PCTS[self.at]),
            _ => false,
        })
    }
}

// Two replicas, merged.

/// Requests replica A serves.
const N_A: usize = 1000;
const SCHEMES: [&str; 3] = ["Exact", "Fixed", "Log-linear"];
/// client_golang's `DefBuckets`, in ms, and +Inf.
const DEF_BUCKETS: [f64; 12] = [
    5.0,
    10.0,
    25.0,
    50.0,
    100.0,
    250.0,
    500.0,
    1000.0,
    2500.0,
    5000.0,
    10_000.0,
    f64::INFINITY,
];

/// The upper edge, in ms, of the log-linear bucket of `value` ms: exact
/// to 1 µs under 256 µs, then 128 steps to every doubling.
pub fn log_linear(value: f64) -> f64 {
    let us = (value * 1000.0).round().max(0.0) as u64;
    if us < 256 {
        return us as f64 / 1000.0;
    }
    let shift = 63 - us.leading_zeros() - 7;
    let hi = ((us >> shift) << shift) + (1u64 << shift) - 1;
    hi as f64 / 1000.0
}

/// The numbers of the merge figure, in ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Merged {
    pub pa: f64,
    pub pb: f64,
    pub avg: f64,
    pub all: f64,
    pub fixed: f64,
    pub log: f64,
}

/// Replica B's size and slowness, and how the p99 of all is estimated.
#[derive(Clone, Debug)]
pub struct Merge {
    nb: u32,
    factor: u32,
    scheme: usize,
}

impl Merge {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            nb: stop(spec.number("b", 100.0) / 10.0, 1, 100) * 10,
            factor: stop(spec.number("factor", 8.0), 1, 20),
            scheme: match spec.text("buckets", "exact") {
                "fixed" => 1,
                "log" => 2,
                _ => 0,
            },
        }
    }

    fn a(&self) -> Vec<f64> {
        replica(N_A, 1.0, 1)
    }

    fn b(&self) -> Vec<f64> {
        replica(self.nb as usize, f64::from(self.factor), 2)
    }

    fn all(&self) -> Vec<f64> {
        let mut all: Vec<f64> = self.a().into_iter().chain(self.b()).collect();
        all.sort_by(f64::total_cmp);
        all
    }

    pub fn numbers(&self) -> Merged {
        let (a, b, all) = (self.a(), self.b(), self.all());
        let (pa, pb) = (nearest(&a, 0.99), nearest(&b, 0.99));
        let counts: Vec<f64> = DEF_BUCKETS
            .iter()
            .map(|bound| all.iter().filter(|t| **t <= *bound).count() as f64)
            .collect();
        let mut log: Vec<f64> = all.iter().map(|t| log_linear(*t)).collect();
        log.sort_by(f64::total_cmp);
        Merged {
            pa,
            pb,
            avg: (pa + pb) / 2.0,
            all: nearest(&all, 0.99),
            fixed: bucket_quantile(0.99, &DEF_BUCKETS, &counts),
            log: nearest(&log, 0.99),
        }
    }

    /// How far the average is from the p99 of all, as a factor ≥ 1.
    pub fn off(&self) -> f64 {
        let m = self.numbers();
        (m.avg / m.all).max(m.all / m.avg)
    }

    fn estimate(&self, m: &Merged) -> Option<f64> {
        match self.scheme {
            1 => Some(m.fixed),
            2 => Some(m.log),
            _ => None,
        }
    }
}

impl Figure for Merge {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let m = self.numbers();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "p99 of A {}, of B {}: average {}",
                ms(m.pa),
                ms(m.pb),
                ms(m.avg)
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "p99 of all {} requests: {}, off by {} times",
                grouped(N_A as u128 + u128::from(self.nb)),
                ms(m.all),
                sig(self.off())
            ),
        );
        let line = match self.estimate(&m) {
            Some(e) => format!(
                "{} buckets estimate it as {} ({} of the exact)",
                SCHEMES[self.scheme],
                ms(e),
                pct(e / m.all)
            ),
            None => "exact: from every request's own time".to_owned(),
        };
        svg.text((8.0, 52.0), "lf-small", &line);
        let rows = [
            (self.a(), "A", 116.0, m.pa),
            (self.b(), "B", 184.0, m.pb),
            (self.all(), "all", 252.0, m.all),
        ];
        let top = rows.iter().flat_map(|(t, ..)| binned(t)).max().unwrap_or(1);
        for (t, name, base, p) in &rows {
            bars(&mut svg, &binned(t), *base, 48.0, top);
            svg.text((8.0, base - 4.0), "lf-small lf-bold", name);
            let x = lx(*p);
            svg.line((x, base - 54.0), (x, *base), "lf-accent-line");
        }
        let xa = lx(m.avg);
        svg.line((xa, 62.0), (xa, 252.0), "lf-bad-line lf-dash");
        if let Some(e) = self.estimate(&m) {
            let xe = lx(e);
            svg.line((xe, 204.0), (xe, 252.0), "lf-good-line lf-dash");
        }
        time_axis(&mut svg, 252.0);
        svg.text(
            (8.0, 300.0),
            "lf-small lf-muted",
            "solid: each row's p99; dashed: the average of A's and B's",
        );
        svg.text(
            (8.0, 322.0),
            "lf-small lf-muted",
            &format!(
                "B: {} requests, {} times slower; buckets: {}",
                self.nb,
                self.factor,
                SCHEMES[self.scheme].to_lowercase()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "b",
                "B's requests",
                (10.0, 1000.0, 10.0),
                f64::from(self.nb),
                format!("{} requests", self.nb),
            ),
            slider(
                "factor",
                "B slower by",
                (1.0, 20.0, 1.0),
                f64::from(self.factor),
                format!("{} times", self.factor),
            ),
            pick("buckets", "Buckets", &SCHEMES, self.scheme),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("b") {
            self.nb = stop(v / 10.0, 1, 100) * 10;
        }
        if let Some(v) = action.set("factor") {
            self.factor = stop(v, 1, 20);
        }
        if let Some(k) = action.picked("buckets") {
            self.scheme = k.min(2);
        }
    }

    fn readout(&self) -> String {
        let m = self.numbers();
        let est = match self.estimate(&m) {
            Some(e) => format!(
                "; {} buckets estimate it as {}",
                SCHEMES[self.scheme].to_lowercase(),
                ms(e)
            ),
            None => String::new(),
        };
        format!(
            "Replica A's p99 is {} and replica B's, over {} requests {} times slower, is {}; their average, {}, is off by {} times from the p99 of all requests, {}{est}.",
            ms(m.pa),
            self.nb,
            self.factor,
            ms(m.pb),
            ms(m.avg),
            sig(self.off()),
            ms(m.all)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "off2" => flag(want, self.off() >= 2.0),
            "buckets" => want == ["exact", "fixed", "log"][self.scheme],
            _ => false,
        })
    }
}

// One server, stepped.

/// Requests simulated, and how many are drawn at once.
const N_Q: usize = 20_000;
const WINDOW: usize = 10;
/// The mean service time, in ms.
const S_MS: f64 = 100.0;
const SERVICES: [&str; 2] = ["Varies", "Constant"];

/// One request: when it arrived, how long it waited, how long its service.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    pub arrive: f64,
    pub wait: f64,
    pub service: f64,
}

/// A single server at a utilisation, its service varying or constant.
#[derive(Clone, Debug)]
pub struct Queue {
    /// The utilisation in percent.
    rho: u32,
    det: bool,
    /// Requests shown so far.
    shown: usize,
}

impl Queue {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            rho: stop(spec.number("rho", 0.5) * 100.0, 30, 98),
            det: spec.text("model", "exp") == "det",
            shown: WINDOW,
        }
    }

    fn rho(&self) -> f64 {
        f64::from(self.rho) / 100.0
    }

    /// The first `n` requests, in ms. Both draws are taken for every
    /// request, so that changing the model keeps the arrivals.
    pub fn run(&self, n: usize) -> Vec<Request> {
        let mut rng = Rng(11);
        let mut out = Vec::with_capacity(n);
        let (mut arrive, mut wait) = (0.0, 0.0_f64);
        for _ in 0..n {
            let s = rng.exp(S_MS);
            let service = if self.det { S_MS } else { s };
            out.push(Request {
                arrive,
                wait,
                service,
            });
            let gap = rng.exp(S_MS / self.rho());
            wait = (wait + service - gap).max(0.0);
            arrive += gap;
        }
        out
    }

    /// The formula's mean wait and mean time in system, in ms, and the
    /// M/M/1 p99 when service varies.
    pub fn formula(&self) -> (f64, f64, Option<f64>) {
        let c2 = if self.det { 0.0 } else { 1.0 };
        let w = S_MS * pk_time(self.rho(), c2);
        let p99 = (!self.det).then(|| S_MS * mm1_quantile(self.rho(), 0.99));
        (w - S_MS, w, p99)
    }

    /// The simulation's mean wait, mean time in system and p99, in ms.
    pub fn simulated(&self) -> (f64, f64, f64) {
        let r = self.run(N_Q);
        let n = r.len() as f64;
        let wait = r.iter().map(|q| q.wait).sum::<f64>() / n;
        let mut t: Vec<f64> = r.iter().map(|q| q.wait + q.service).collect();
        let mean = t.iter().sum::<f64>() / n;
        t.sort_by(f64::total_cmp);
        (wait, mean, nearest(&t, 0.99))
    }

    /// How many were in the system when the last shown request arrived.
    pub fn ahead(&self) -> usize {
        let r = self.run(self.shown);
        let last = r[self.shown - 1];
        r[..self.shown - 1]
            .iter()
            .filter(|q| q.arrive + q.wait + q.service > last.arrive)
            .count()
    }
}

impl Figure for Queue {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (fw, ft, fp) = self.formula();
        let (sw, st, sp) = self.simulated();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "ρ = {}, service {}: formula wait {}, in system {}{}",
                tidy(self.rho(), 2),
                SERVICES[usize::from(self.det)].to_lowercase(),
                ms(fw),
                ms(ft),
                fp.map_or(String::new(), |p| format!(", p99 {}", ms(p)))
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "simulated 20 000: wait {}, in system {}, p99 {}",
                ms(sw),
                ms(st),
                ms(sp)
            ),
        );
        let r = self.run(self.shown);
        let first = self.shown - WINDOW;
        let window = &r[first..];
        let t0 = window[0].arrive;
        let t1 = window
            .iter()
            .map(|q| q.arrive + q.wait + q.service)
            .fold(t0 + 1.0, f64::max);
        let (gx0, gx1) = (60.0, X1);
        let x = |t: f64| (gx0 + (gx1 - gx0) * (t - t0) / (t1 - t0)).round();
        for (k, q) in window.iter().enumerate() {
            let y = 56.0 + 19.0 * k as f64;
            svg.text((8.0, y + 12.0), "lf-small", &format!("#{}", first + k + 1));
            let (a, b, c) = (
                x(q.arrive),
                x(q.arrive + q.wait),
                x(q.arrive + q.wait + q.service),
            );
            if b - a >= 1.0 {
                svg.rect((a, y + 2.0, b - a, 12.0), 0.0, "lf-fill-warn");
            }
            svg.rect((b, y + 2.0, (c - b).max(1.0), 12.0), 0.0, "lf-c2");
            svg.line((a, y), (a, y + 16.0), "lf-line");
        }
        svg.line((gx0, 252.0), (gx1, 252.0), "lf-line");
        svg.text((gx0, 268.0), "lf-small", "0 ms");
        svg.text(
            (gx1, 268.0),
            "lf-end lf-small",
            &format!("{} ms", grouped((t1 - t0).round() as u128)),
        );
        svg.text(
            (8.0, 296.0),
            "lf-small lf-muted",
            "shaded: waiting; filled: being served; tick: arrival",
        );
        svg.text(
            (8.0, 318.0),
            "lf-small",
            &format!(
                "request {} arrived to find {} in the system",
                self.shown,
                self.ahead()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rho",
                "Utilisation",
                (0.3, 0.98, 0.01),
                self.rho(),
                format!("ρ = {}", tidy(self.rho(), 2)),
            ),
            pick("model", "Service", &SERVICES, usize::from(self.det)),
            button("step", "Next arrival", self.shown < 200),
            button("reset", "Back to the start", self.shown > WINDOW),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("rho") {
            self.rho = stop(v * 100.0, 30, 98);
        }
        if let Some(k) = action.picked("model") {
            self.det = k == 1;
        }
        match action.pressed() {
            Some("step") => self.shown = (self.shown + 1).min(200),
            Some("reset") => self.shown = WINDOW,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (fw, ft, fp) = self.formula();
        let (sw, st, sp) = self.simulated();
        format!(
            "At ρ = {} with service that {}, the formula gives a mean wait of {} and a mean time in the system of {}{}; 20 000 simulated requests waited {} on average and spent {} in the system, p99 {}; request {} arrived to find {} in the system.",
            tidy(self.rho(), 2),
            if self.det { "is constant" } else { "varies" },
            ms(fw),
            ms(ft),
            fp.map_or(String::new(), |p| format!(" with a p99 of {}", ms(p))),
            ms(sw),
            ms(st),
            ms(sp),
            self.shown,
            self.ahead()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (fw, _, _) = self.formula();
        all_wanted(goal, |key, want| match key {
            "model" => want == if self.det { "det" } else { "exp" },
            "even" => flag(want, (fw / S_MS - 1.0).abs() <= 0.02),
            "rho" => is(want, self.rho()),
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
        let lesson = latency();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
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
        assert_eq!(number(".samples"), Some(10_000.0));
        assert_eq!(number(".bucket"), Some(450.0));
        assert!((number(".md1").unwrap() - 2.0).abs() < 1e-9);
        assert_eq!(number(".little"), Some(12.0));
        assert!((number(".e2e").unwrap() - 10.46).abs() < 1e-9);
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {}", q.prompt, q.explain),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains("{RUN}") && !all.contains("{MERGE"));
        assert!(!all.contains('—'), "an em dash");
        assert!(all.contains("Next: Batching: static, dynamic, continuous."));
    }

    #[test]
    fn the_numbers_of_the_text() {
        // Dean and Barroso's example.
        assert!((1.0 - 0.99_f64.powi(100) - 0.634).abs() < 0.001);
        assert!((1.0 - 0.9999_f64.powi(2000) - 0.181).abs() < 0.001);
        // The fan-out answer: p99.97 is the loosest at 30 calls.
        let q = 0.99_f64.powf(1.0 / 30.0);
        assert!(q > 0.9995 && q < 0.9997, "{q}");
        // The knee table: means and the M/M/1 p99.
        assert!((pk_time(0.5, 1.0) - 2.0).abs() < 1e-12);
        assert!((pk_time(0.9, 1.0) - 10.0).abs() < 1e-9);
        assert!((pk_time(0.95, 0.0) - 10.5).abs() < 1e-9);
        assert!((pk_time(0.8, 0.0) - 3.0).abs() < 1e-9);
        assert!((mm1_quantile(0.95, 0.99) / mm1_quantile(0.9, 0.99) - 2.0).abs() < 1e-9);
        // The run printed the formulas this file computes.
        for rho in [0.5, 0.8, 0.9, 0.95] {
            let w = format!("{:10.2}", pk_time(rho, 1.0));
            let p99 = format!("{:10.2}", mm1_quantile(rho, 0.99));
            let d = format!("{:10.2}", pk_time(rho, 0.0));
            assert!(RUN.contains(&w) && RUN.contains(&p99) && RUN.contains(&d));
        }
        assert!(RUN.contains("0.95    20.21") && RUN.contains("52.96"));
        assert!(PROGRAM.contains("Lindley") && MERGE_PROGRAM.contains("fn fast("));
        // The M/D/1 question, and the bucket.
        assert!((MD_S * pk_time(MD_RHO, 0.0) - 2.0).abs() < 1e-9);
        assert!((MD_S * pk_time(MD_RHO, 1.0) - 3.2).abs() < 1e-9);
        let b = bucket_quantile(0.99, &[0.25, 0.5, f64::INFINITY], &[970.0, 995.0, 1000.0]);
        assert!((b - 0.45).abs() < 1e-12);
        // Prometheus: the +Inf bucket gives the bound below it.
        let inf = bucket_quantile(0.99, &[0.25, 0.5, f64::INFINITY], &[900.0, 950.0, 1000.0]);
        assert!((inf - 0.5).abs() < 1e-12);
        // Goodput.
        assert!(GOOD_B.0 * GOOD_B.1 > GOOD_A.0 * GOOD_A.1);
        assert!(GOOD_A.0 > GOOD_B.0);
    }

    #[test]
    fn the_merge_figure_is_the_run() {
        let m = Merge::new(&fig("lat-merge")).numbers();
        assert!(MERGE_RUN.contains(&format!("p99 {:.1} ms", m.pa)), "{m:?}");
        assert!(MERGE_RUN.contains(&format!("p99 {:.1} ms", m.pb)), "{m:?}");
        assert!(MERGE_RUN.contains(&format!("{:.1} ms", m.avg)), "{m:?}");
        assert!(MERGE_RUN.contains(&format!("{:.1} ms", m.all)), "{m:?}");
        let all = Merge::new(&fig("lat-merge")).all();
        let slower = all.iter().filter(|t| **t > m.avg).count();
        assert_eq!(slower, 48);
        // Estimates: fixed buckets within their bucket, log-linear within 1%.
        assert!(m.fixed > 500.0 && m.fixed <= 1000.0, "{}", m.fixed);
        assert!((m.log / m.all - 1.0).abs() < 0.01, "{}", m.log);
        assert!(m.log >= m.all);
    }

    #[test]
    fn the_merge_goal_is_reachable() {
        let mut f = Merge::new(&fig("lat-merge"));
        assert!(!f.reached("off2=1"));
        f.act(&set("b", 10.0));
        f.act(&set("factor", 10.0));
        assert!(f.reached("off2=1"), "{}", f.readout());
        let m = f.numbers();
        // The p99 of all is A's slowest.
        assert!((m.all - f.a()[N_A - 1]).abs() < 1e-12);
        assert!(m.avg / m.all > 4.0);
        f.act(&choose("buckets", 1));
        assert!(f.draw().contains("Fixed buckets estimate it as"));
        f.act(&choose("buckets", 2));
        assert!(f.reached("buckets=log"));
        // Equal replicas: nothing to be wrong about.
        let mut same = Merge::new(&fig("lat-merge"));
        same.act(&set("b", 1000.0));
        same.act(&set("factor", 1.0));
        assert!(same.off() < 1.1);
        assert!((log_linear(0.1) - 0.1).abs() < 1e-12);
        assert!((log_linear(1000.0) - 1000.0) / 1000.0 < 1.0 / 128.0);
    }

    #[test]
    fn the_tail_goal_is_reachable() {
        let mut h = Hist::new(&fig("lat-hist"));
        let s = h.stats();
        assert!(s.mean > 40.0 && s.mean < 50.0 && s.p99 < 76.0, "{s:?}");
        assert!(!h.reached("mean100=1&p99s=1"));
        h.act(&set("slow", 1.5));
        h.act(&set("factor", 45.0));
        assert!(h.reached("mean100=1&p99s=1"), "{}", h.readout());
        // At 1% slow the p99 is still a fast request.
        h.act(&set("slow", 1.0));
        assert!(!h.reached("p99s=1"));
        h.act(&set("slow", 1.1));
        assert!(h.reached("p99s=1"));
        // A factor of 40 is not enough for the fastest slow request.
        h.act(&set("slow", 3.0));
        h.act(&set("factor", 40.0));
        assert!(h.times().iter().filter(|t| **t > 900.0).count() == 30);
        assert!(h.draw().contains("p99.9"));
    }

    #[test]
    fn the_fan_goal_is_reachable() {
        let mut f = Fan::new(&fig("lat-fan").set("calls", 30));
        assert!(!f.reached("calls=30&best=1"));
        f.act(&set("pct", 5.0));
        assert!(!f.reached("calls=30&best=1"));
        f.act(&set("pct", 6.0));
        assert!(f.reached("calls=30&best=1&pct=99.97"), "{}", f.readout());
        f.act(&set("pct", 7.0));
        assert!(f.reached("meet99=1") && !f.reached("best=1"));
        // The simulation is a sample of the formula.
        let mut g = Fan::new(&fig("lat-fan").set("calls", 100));
        let sim = g.simulated() as f64 / 1000.0;
        assert!((sim - g.meet()).abs() < 0.05, "{sim}");
        g.act(&set("calls", 1.0));
        assert!(g.draw().contains("1% of pages miss"));
    }

    #[test]
    fn the_queue_matches_its_formulas() {
        let mut q = Queue::new(&fig("lat-queue"));
        let (fw, ft, fp) = q.formula();
        assert!((fw - 100.0).abs() < 1e-9 && (ft - 200.0).abs() < 1e-9);
        assert!((fp.unwrap() - 921.0).abs() < 0.1);
        let (sw, st, _) = q.simulated();
        assert!((st / ft - 1.0).abs() < 0.08, "{sw} {st}");
        q.act(&choose("model", 1));
        let (fw, _, fp) = q.formula();
        assert!((fw - 50.0).abs() < 1e-9 && fp.is_none());
        let (sw, ..) = q.simulated();
        assert!((sw / fw - 1.0).abs() < 0.1, "{sw}");
        // Stepping shows the next request and counts who is ahead.
        let before = q.draw();
        q.act(&Action::Press("step".to_owned()));
        assert!(q.draw().contains("#11") && !before.contains("#11"));
        let r = q.run(11);
        assert!(r.windows(2).all(|w| w[1].arrive >= w[0].arrive));
        q.act(&Action::Press("reset".to_owned()));
        assert!(q.draw().contains("request 10 arrived"));
    }

    #[test]
    fn the_even_wait_goal_is_reachable() {
        let mut q = Queue::new(&fig("lat-queue").set("model", "det"));
        assert!(!q.reached("model=det&even=1"));
        q.act(&set("rho", 0.66));
        assert!(!q.reached("model=det&even=1"));
        q.act(&set("rho", 0.67));
        assert!(q.reached("model=det&even=1"), "{}", q.readout());
        // With service that varies, 0.5 is the point.
        let mut e = Queue::new(&fig("lat-queue"));
        assert!(e.reached("model=exp&even=1"));
        e.act(&set("rho", 0.67));
        assert!(!e.reached("even=1"));
    }

    #[test]
    fn figures_are_found_by_id() {
        for id in ["lat-hist", "lat-fan", "lat-merge", "lat-queue"] {
            let f = figure(&fig(id)).unwrap();
            assert!(!f.draw().is_empty() && f.readout().ends_with('.'), "{id}");
        }
        assert!(figure(&fig("lat-none")).is_none());
    }
}
