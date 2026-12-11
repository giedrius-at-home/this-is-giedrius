//! Lesson 4 of the capstone: Drukte's serving path, from the model in the
//! registry to an answer within 200 ms, and what the server does when
//! there are too many requests, a new model, or none.
//!
//! Its figures: a discrete-event simulation of c servers sharing one
//! queue, beside the M/M/1 and M/M/c formulas; the capacity plan, with
//! replicas from a peak, a measured capacity, a target utilisation and
//! one spare, in normal running and with one replica gone; a burst above
//! capacity against a queue bound and a deadline; and a canary share with
//! the requests a two-proportion test needs, beside one run on a fixed
//! sequence.
//!
//! Read on 9 December 2026: RFC 9110 (section 15.6.4, 503 Service
//! Unavailable; section 10.2.3, Retry-After); RFC 6585 (section 4, 429
//! Too Many Requests); "Site Reliability Engineering", chapters 21
//! ("Handling Overload") and 22 ("Addressing Cascading Failures"); the
//! Wikipedia pages "M/M/1 queue" (edited 18 November 2026), "M/M/c queue"
//! and "Pollaczek–Khinchine formula"; the README of wrk2 (Gil Tene);
//! Directive 2000/84/EC on summer-time arrangements (EUR-Lex). The
//! hour-of-week instants were checked against Python's `zoneinfo` on this
//! machine. The two-proportion formula is the normal approximation,
//! derived in the text and computed here.

use std::collections::VecDeque;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, grouped, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![serving()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "csrv-queue" => Box::new(Queue::new(spec)),
        "csrv-capacity" => Box::new(Capacity::new(spec)),
        "csrv-overload" => Box::new(Overload::new(spec)),
        "csrv-canary" => Box::new(Canary::new(spec)),
        _ => return None,
    })
}

// Drukte's numbers for this lesson, all the example's choices.

/// Requests a second at the peak (lesson 1).
const PEAK: f64 = 50.0;
/// A replica's work per request, mean, in ms, and its rate a second.
const WORK_MS: f64 = 20.0;
const MU: f64 = 1000.0 / WORK_MS;
/// The server's share of the 200 ms, at the 99th percentile, in ms.
const SHARE_MS: f64 = 150.0;

/// ln 100: the 99th percentile of an exponential, in means.
fn ln100() -> f64 {
    100_f64.ln()
}

/// The 99th percentile of time in an M/M/1 system, in ms.
fn mm1_p99_ms(mu: f64, lam: f64) -> f64 {
    if lam >= mu {
        f64::INFINITY
    } else {
        1000.0 * ln100() / (mu - lam)
    }
}

/// The mean time in an M/M/1 system, in ms.
fn mm1_mean_ms(mu: f64, lam: f64) -> f64 {
    1000.0 / (mu - lam)
}

/// The highest rate at which one M/M/1 replica meets the server's share.
fn mm1_max_rate() -> f64 {
    MU - ln100() / (SHARE_MS / 1000.0)
}

/// Erlang's C formula: the chance that an arrival waits, with `c`
/// servers and offered load `a` = λ ÷ μ.
fn erlang_c(c: u32, a: f64) -> f64 {
    let rho = a / f64::from(c);
    if rho >= 1.0 {
        return 1.0;
    }
    let mut term = 1.0;
    let mut sum = 0.0;
    for k in 0..c {
        sum += term;
        term *= a / f64::from(k + 1);
    }
    let top = term / (1.0 - rho);
    top / (sum + top)
}

/// P(time in an M/M/c system > t), first come first served, service at
/// rate `MU` each: no wait with chance 1 − C, else an exponential wait at
/// rate cμ − λ, plus the service.
fn mmc_tail(c: u32, lam: f64, t: f64) -> f64 {
    let cap = f64::from(c) * MU;
    if lam >= cap {
        return 1.0;
    }
    let wait = erlang_c(c, lam / MU);
    let th = cap - lam;
    let both = if (th - MU).abs() < 1e-9 {
        (1.0 + MU * t) * (-MU * t).exp()
    } else {
        (th * (-MU * t).exp() - MU * (-th * t).exp()) / (th - MU)
    };
    (1.0 - wait) * (-MU * t).exp() + wait * both
}

/// The `q` quantile of time in an M/M/c system, in ms.
fn mmc_quantile_ms(c: u32, lam: f64, q: f64) -> f64 {
    if lam >= f64::from(c) * MU {
        return f64::INFINITY;
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    while mmc_tail(c, lam, hi) > 1.0 - q {
        hi *= 2.0;
    }
    for _ in 0..100 {
        let mid = (lo + hi) / 2.0;
        if mmc_tail(c, lam, mid) > 1.0 - q {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi * 1000.0
}

/// The mean time in an M/M/c system, in ms.
fn mmc_mean_ms(c: u32, lam: f64) -> f64 {
    1000.0 * (erlang_c(c, lam / MU) / (f64::from(c) * MU - lam) + 1.0 / MU)
}

/// The Pollaczek–Khinchine mean wait in the queue, in ms.
fn pk_wait_ms(rho: f64, service_ms: f64, cv2: f64) -> f64 {
    rho / (1.0 - rho) * (1.0 + cv2) / 2.0 * service_ms
}

#[allow(clippy::too_many_lines)]
fn serving() -> Lesson {
    let max1 = mm1_max_rate();
    let rows: String = [10.0, 20.0, 30.0, 45.0]
        .iter()
        .map(|lam| {
            format!(
                "{:<6} {:<6} {:>6} ms {:>8} ms\n",
                tidy(*lam, 0),
                tidy(lam / MU, 1),
                tidy(mm1_mean_ms(MU, *lam), 0),
                tidy(mm1_p99_ms(MU, *lam), 0),
            )
        })
        .collect();
    let h1 = Queue::highest(1);
    let h2 = Queue::highest(2);
    let at_h1 = Queue::simulate(1, h1);
    let past_h1 = Queue::simulate(1, h1 + 1);
    let twice = Queue::simulate(2, 2 * h1);
    let half2 = f64::from(h2) / 2.0;
    let o_none = Overload::with(O_NONE_BOUND, O_NONE_DEADLINE).run();
    let o_dl = Overload::with(O_NONE_BOUND, O_GOOD_DEADLINE).run();
    let o_dl_late = Overload::with(O_NONE_BOUND, O_GOOD_DEADLINE + 10).run();
    let bounds: Vec<u32> = (0..O_NONE_BOUND)
        .filter(|b| Overload::with(*b, O_NONE_DEADLINE).goal_met())
        .collect();
    let (b_lo, b_hi) = (
        bounds.first().copied().unwrap_or(0),
        bounds.last().copied().unwrap_or(0),
    );
    let below = Overload::with(b_lo.saturating_sub(1), O_NONE_DEADLINE).run();
    let canary_best = Canary::smallest(2, 4);
    let c_best = Canary::with(canary_best, 2, 4);
    let c_before = Canary::with(canary_best - 1, 2, 4);
    let c_half = Canary::with(50, 2, 4);
    let c_start = Canary::new(&fig("csrv-canary"));
    let (o_closed, o_open) = (omission_closed(), omission_open());
    Lesson::new("capstone", "serving", "The serving path", 30)
    .summary("Serve Drukte's forecasts within 200 ms: spend the budget stage by stage, predict the tail from utilisation with queueing formulas, plan replicas with one spare, refuse rather than answer late under overload, limit retries, change the model with a canary sized by calculation, keep training and serving in step, and measure with an open-loop load test.")
    .text(
        r#"
**From the registry to an answer.** The training path ended with a model in the registry and a pointer to it. This lesson takes arrows (6) and (7) of the design: the server reads the newest model, and it answers. Contract (7) says how: "an answer within 200 ms at the 99th percentile, with the model version that gave it; a refusal, not a late answer, under overload". A request and its answer, as the design asks for them:

```
GET /forecast?station=112&hour=2026-12-14T07:00:00Z
```

```json
{"station": 112, "hour": "2026-12-14T07:00:00Z", "hour_of_week": 8,
 "checkins": 41.3, "model": "v124", "snapshot": 1577895, "stale": false}
```

The hour is an instant in UTC, so it means one moment whatever the client's clock; the server turns it into the hour of the week in Amsterdam, Monday 08:00, hour 8. The answer names the model and the table version it was trained on, so a strange forecast leads straight to its run's record. (The 41.3 is made up.)

**The 200 ms, spent stage by stage**, as the example's choice:

```
network, there and back   up to  50 ms   at the 99th percentile
in the server             up to 150 ms   at the 99th percentile, of which
  work                    about  20 ms   parse, look up, encode: the mean
  queue                   the rest       waiting for a free worker
total                           200 ms
```

Adding the two percentiles is the cautious side: the first lesson showed that independent stages are usually faster together than their percentiles' sum. The 20 ms of work is a choice as well: a look-up in 400 × 168 numbers takes microseconds, and the 20 ms stands for the regression to come, on a slow core. The lab stands for it with a sleep of the same mean. The work is the part that programming makes faster; the queue is decided by how busy the server is. A server that receives λ requests a second, each taking S seconds of work on average, is busy a share **ρ = λ × S** of the time, its **utilisation**, and μ = 1 ÷ S is the most it can answer in a second.
"#,
    )
    .number(
        "busy",
        "A replica does 20 ms of work per request on average and receives 30 requests a second. What share of the time is it busy, in percent?",
        60.0,
        "%",
        &format!(
            "ρ = λ × S = 30 × 0.020 s = 0.6: 60%. In rates: μ = 1 ÷ 0.020 s = 50 a second, and ρ = λ ÷ μ = 30 ÷ 50.

The tempting reading of the other 40% is room for 40% more traffic before anything happens. Something happens long before: as the next steps show, at 60% busy a request's 99th percentile in this replica is already {} ms, of which 20 ms on average is work and the rest waiting. At 30 a second this replica has broken its 150 ms.",
            tidy(mm1_p99_ms(MU, 30.0), 0),
        ),
    )
    .hint("Requests a second times seconds of work per request.")
    .text(
        &format!(
            r#"
**Loading a model, and staying up when none comes.** At start the server reads the highest pointer in `models/drukte/pointers/`, downloads the model it names, checks its SHA-256 against the pointer, and builds its table; only then does it say it is ready. Every minute (the example's choice) it looks for a higher pointer. When one appears, it loads the new model beside the old one and swaps them in one step:

```rust
use std::sync::{{Arc, RwLock}};

/// Forecasts for 400 stations × 168 hours of the week, and their origin.
struct Model {{
    version: u32,
    snapshot: u64,
    checkins: Vec<f32>,
}}

struct Current(RwLock<Arc<Model>>);

impl Current {{
    /// What a request uses: the model in service when it started.
    fn get(&self) -> Arc<Model> {{
        Arc::clone(&self.0.read().unwrap())
    }}

    /// The loader's swap: a whole model in, a whole model out.
    fn swap(&self, new: Model) {{
        *self.0.write().unwrap() = Arc::new(new);
    }}
}}
```

A request holds its own `Arc` for its whole life, so the forecast and the version it reports come from one model, and a request that started before the swap finishes on the old one, which is freed when the last such request ends. For a moment two models are in memory: 67 200 `f32`s are {} each, nothing here, but a model of gigabytes must leave room for two.

Two failures are written down before they happen. **No new model by 06:00**: the server keeps answering with the one it has, which contract (6) allows, sets `"stale": true` in its answers, and exports the model's age as a metric that the lesson on operations alerts on. **The registry unreachable**: the same, and the loader retries with backoff (below). At start, with no registry, the server loads the copy of its last model that it keeps on local disk, checked against its checksum; with no copy either it does not become ready, because a forecast from no model is worse than a refusal.
"#,
            size(67_200.0 * 4.0),
        ),
    )
    .text(
        &format!(
            r#"
**Queueing decides the tail.** *Backpressure* gave the mean time in an M/M/1 system (one server, first come first served, arrivals at random at rate λ, exponential work at rate μ): W = 1 ÷ (μ − λ). The tail needs one more fact. For first come, first served, the time a request spends in the system, waiting and served, is itself exponential with rate μ − λ: the Wikipedia page "M/M/1 queue" gives its Laplace transform as (μ − λ) ÷ (s + μ − λ), which is the transform of exactly that. So

```
P(time > t) = e^(−(μ − λ) t)
99th percentile:  e^(−(μ − λ) t) = 0.01   →   t₉₉ = ln 100 ÷ (μ − λ) ≈ 4.6 ÷ (μ − λ)
```

The 99th percentile is 4.6 times the mean, at every load. For Drukte's replica, μ = 50 a second:

```
λ /s   ρ        mean      99th percentile
{rows}```

Both columns grow as 1 ÷ (1 − ρ), without bound as ρ nears 1. Hold the 150 ms share against them: one replica may take at most λ = μ − ln 100 ÷ 0.15 s = {} a second, {} busy. That is why a service is planned at a **target utilisation** well under 1, and why the target comes from the latency objective, not from the server's top speed.
"#,
            tidy(max1, 1),
            percent(max1 / MU),
        ),
    )
    .about(
        "p99",
        "The same replica, μ = 50 a second, receives 40 requests a second. By the M/M/1 model, what is the 99th percentile of a request's time in the server, in ms?",
        mm1_p99_ms(MU, 40.0),
        1.0,
        "ms",
        &format!(
            "μ − λ = 10 a second, so the mean is 1 ÷ 10 s = {} ms and the 99th percentile ln 100 ÷ 10 s = {} ms, at ρ = 0.8.

The tempting answer scales the {} ms of 30 a second by a third, for a third more traffic. It doubles instead, because the room left, μ − λ, sits in the denominator, and it halves from 20 to 10. And the percentile is 4.6 times the mean, not twice: an exponential's tail is long.",
            tidy(mm1_mean_ms(MU, 40.0), 0),
            tidy(mm1_p99_ms(MU, 40.0), 1),
            tidy(mm1_p99_ms(MU, 30.0), 0),
        ),
    )
    .hint("ln 100 ≈ 4.605, divided by μ − λ in requests a second, gives seconds.")
    .figure(
        fig("csrv-queue"),
        &format!(
            "A discrete-event simulation of c servers that share one queue, first come first served, each doing {} ms of work on average (exponential), with arrivals at random at the rate you set: {} requests, the arrival gaps and the work drawn from one fixed sequence. Above, the queue and the servers; below, the 99th percentile of the time in the system by the formula for every rate (for c above 1, from Erlang's C formula, two steps on), the server's share of 150 ms, and the simulated percentile at your rate. It starts with one server at 10 a second. The work and the share are the example's choices.",
            tidy(WORK_MS, 0),
            grouped(Q_N as u128),
        ),
    )
    .goal(
        "onerate",
        "With one server, find the highest arrival rate, in whole requests a second, at which the simulated 99th percentile stays within 150 ms.",
        fig("csrv-queue"),
        "servers=1&p99_max=150&highest=1",
        &format!(
            "{h1} a second: the simulation's 99th percentile is {} ms, the formula's {} ms. At {} the simulation gives {} ms and the formula {} ms. The formula's own limit, 50 − ln 100 ÷ 0.15, is {}, and the simulation of {} requests lands within a few per cent of it.

Now set two servers. Twice the rate, {}, is easy: {} ms. The highest rate that meets 150 ms is {h2}, more than three times one server's. Two servers that each keep their own queue, with arrivals split at random, are two M/M/1 queues at {} a second each: ln 100 ÷ (50 − {}) s = {} ms. The shared queue wins because a request never waits behind another while a server stands idle.",
            tidy(at_h1.p99, 1),
            tidy(mmc_quantile_ms(1, f64::from(h1), 0.99), 1),
            h1 + 1,
            tidy(past_h1.p99, 1),
            tidy(mmc_quantile_ms(1, f64::from(h1 + 1), 0.99), 1),
            tidy(max1, 1),
            grouped(Q_N as u128),
            2 * h1,
            tidy(twice.p99, 0),
            tidy(half2, 0),
            tidy(half2, 0),
            tidy(mm1_p99_ms(MU, half2), 0),
        ),
    )
    .hint("Raise the rate one step at a time and watch the simulated 99th percentile below the chart.")
    .text(
        &format!(
            r#"
**Several servers, and work that varies.** With c servers sharing one queue (M/M/c), a request waits only if all c are busy. The chance of that is **Erlang's C formula**, as the Wikipedia page "M/M/c queue" gives it, with a = λ ÷ μ and ρ = a ÷ c:

```
C(c, a) = [aᶜ ÷ c! ÷ (1 − ρ)] ÷ [ Σ over k = 0 … c − 1 of aᵏ ÷ k!  +  aᶜ ÷ c! ÷ (1 − ρ) ]
mean time in the system = C(c, a) ÷ (cμ − λ) + 1 ÷ μ
```

Drukte's peak on two servers sharing a queue: a = 1, ρ = 0.5, C = 1 ÷ 3, a mean of {} ms and a 99th percentile of {} ms. On two separate servers at 25 a second each: {} ms and {} ms. One queue in front of all workers is the cheapest capacity there is, and a load balancer that sends each request to the least busy replica comes closer to it than one that picks at random. (The figure's percentiles for c above 1 use the distribution of the wait for first come, first served: none with chance 1 − C, otherwise exponential at rate cμ − λ.)

Real work is not exponential. Say a forecast with its answer in a cache takes 2 ms and one that misses takes 60: with 31% misses the mean is 20 ms, and the work varies about 1.8 times as much as the exponential's (C², below, about 1.8). For one server and any distribution of work (M/G/1), the **Pollaczek–Khinchine formula** gives the mean wait in the queue; with the squared coefficient of variation C² = variance ÷ mean² of the work, it reads

```
Wq = ρ ÷ (1 − ρ) × (1 + C²) ÷ 2 × S
```

At ρ = 0.6 and S = 20 ms, constant work (C² = 0) waits {} ms, exponential work (C² = 1) {} ms, and work as variable as C² = 4 waits {} ms: the same mean work and the same load, and two and a half times the exponential's wait. Variability is load: making the work steadier buys what making it faster buys.
"#,
            tidy(mmc_mean_ms(2, PEAK), 1),
            tidy(mmc_quantile_ms(2, PEAK, 0.99), 0),
            tidy(mm1_mean_ms(MU, PEAK / 2.0), 0),
            tidy(mm1_p99_ms(MU, PEAK / 2.0), 0),
            tidy(pk_wait_ms(0.6, WORK_MS, 0.0), 0),
            tidy(pk_wait_ms(0.6, WORK_MS, 1.0), 0),
            tidy(pk_wait_ms(0.6, WORK_MS, 4.0), 0),
        ),
    )
    .text(
        r#"
**The capacity plan** runs the same arithmetic backwards, in five lines (the lesson "Load testing and capacity planning" of "Inference serving" is named for this):

1. **Peak**: 50 requests a second, from the first lesson.
2. **Capacity of one replica, measured**: the lab drives one replica at rising open-loop rates and finds μ, the rate at which it is busy all the time. Here, 50 a second (the lab's replica has two workers and a sleep for the work, so its μ is 100 by construction, and it is driven at fractions of that).
3. **Target utilisation**: the share at which a replica still meets the objective, from the queueing above, not from habit.
4. **N + 1**: the replicas the peak needs at the target, plus one, so that one may fail, or be taken out to install the next version, at the peak without breaking the objective.
5. **Cost**: the replicas in cores and machines. The spare protects against a failed machine only if no two replicas share one: four replicas on the ARM server's two cores and two laptops lose two at once when the server goes.
"#,
    )
    .figure(
        fig("csrv-capacity"),
        "Drukte's plan: the peak, one replica's measured capacity, the target utilisation, and whether one replica is spare. The figure computes the replicas, ⌈peak ÷ (target × capacity)⌉ plus the spare, and for normal running and with one replica gone the rate each replica gets, how busy it is, and its 99th percentile by the M/M/1 formula, with requests split evenly at random between replicas. The server's share of the objective is 150 ms.",
    )
    .goal(
        "plan",
        "At Drukte's peak of 50 a second, with replicas of 50 a second and one spare, find a target utilisation that gives the fewest replicas that still meet 150 ms with one replica gone.",
        fig("csrv-capacity"),
        "peak=50&cap=50&spare=1&oneok=1&fewest=1",
        &format!(
            "Four replicas, from any target from 34% to 49%: three needed (at 40%, ⌈50 ÷ (0.4 × 50)⌉ = ⌈2.5⌉ = 3), plus one. In normal running each takes 12.5 a second, 25% busy, with a 99th percentile of {} ms; with one gone each takes 16.7, 33% busy, {} ms. From 50% to 99%, two are needed and three planned, and with one gone the other two take 25 a second each: {} ms. Below 34%, five, and the fifth buys nothing the objective asks.

The shared queue of the step before does it with three: two servers sharing one queue meet 150 ms at 50 a second ({} ms). Sending each request to the least busy replica is worth a machine.",
            tidy(mm1_p99_ms(MU, PEAK / 4.0), 0),
            tidy(mm1_p99_ms(MU, PEAK / 3.0), 0),
            tidy(mm1_p99_ms(MU, PEAK / 2.0), 0),
            tidy(mmc_quantile_ms(2, PEAK, 0.99), 0),
        ),
    )
    .hint("Lower the target utilisation step by step and watch the line for one replica gone.")
    .number(
        "replicas",
        "A bigger city: a peak of 120 requests a second, replicas of 50 a second each, a target utilisation of 60%, and N + 1. How many replicas?",
        5.0,
        "replicas",
        &format!(
            "120 ÷ (0.6 × 50) = 120 ÷ 30 = 4 exactly, so 4 are needed, and one spare makes 5. The tempting 6 rounds an exact division up once more, or adds the spare twice.

Then check the target against the objective, in the figure: in normal running each replica takes 24 a second, and its 99th percentile is {} ms; with one gone, 30 a second and {} ms. Both break 150 ms. A plan is only as good as its target, and 60% is a habit, not a result of this objective: the M/M/1 queue allowed {}.",
            tidy(mm1_p99_ms(MU, 24.0), 0),
            tidy(mm1_p99_ms(MU, 30.0), 0),
            percent(max1 / MU),
        ),
    )
    .with(
        fig("csrv-capacity")
            .set("peak", 120)
            .set("target", 60),
    )
    .hint("Peak divided by what one replica may carry at the target, rounded up, then the spare.")
    .text(
        r#"
**Overload.** Arrivals sometimes pass capacity: news of a closed line, a client stuck in a loop. Without limits, the queue grows for as long as the burst lasts and then takes as long again to drain, and every request in it is answered late: work done for answers nobody can use. Three tools turn that into answers in time and quick refusals (the lesson "Queues, admission and backpressure" of "Inference serving" is named for them):

- A **bounded queue**. "Site Reliability Engineering", chapter 22, "Addressing Cascading Failures": "Usually, if the queue is full, the server will reject new requests", and "it is usually better to have small queue lengths relative to the thread pool size (e.g., 50% or less)".
- A **deadline**. The same chapter: "It's usually wise to set a deadline." A request that has waited past it is dropped when a worker reaches it, without doing its work.
- A **refusal that says so**. RFC 9110 defines 503 (Service Unavailable): the server "is currently unable to handle the request due to a temporary overload or scheduled maintenance, which will likely be alleviated after some delay", and it "MAY send a Retry-After header field". RFC 6585 defines 429 (Too Many Requests): "the user has sent too many requests in a given amount of time". So Drukte answers its own overload with 503 and `Retry-After: 1` (a delay in seconds), and a client over its own quota with 429.

A refusal costs microseconds and tells the client at once; a late answer costs the work and tells it nothing it can use.
"#,
    )
    .figure(
        fig("csrv-overload"),
        "Four minutes of Drukte's service in a model: two workers sharing one queue, each request taking 10 to 30 ms of work, arrivals at random at 50 a second, except in the second minute, a burst at 150 a second, half again the workers' capacity of 100. Set a bound on the queue and a deadline for waiting. The bars count, every 4 seconds, the requests answered within 150 ms, answered later, and refused (at a full queue or at the deadline); below are the totals and the time the queue takes to empty after the burst. It starts with neither limit. The rates and the work are the model's choices.",
    )
    .goal(
        "nolate",
        "Find a queue bound or a deadline, or both, with which no request is answered late, at least 80% of all requests are answered in time, and the queue empties within 10 seconds of the burst's end.",
        fig("csrv-overload"),
        "late=0&intime_min=80&recover_max=10",
        &format!(
            "A deadline of {} ms does it: no request waits longer, the longest work is 30 ms, so nothing passes 150 ms. {} are answered in time ({}), {} refused, and the queue is empty {} s after the burst. At {} ms, {} are late. A bound does it too, from {} to {} places: at {}, the queue refuses so often in normal running that only {} are in time.

With neither, {} of {} requests are answered late, only {} in time, and the queue needs {} s to drain. And notice the refusals hardly move: between 3 100 and 3 400 in every setting that works, the burst's excess of 50 a second for a minute. Overload has a fixed price; the choice is only whether the rest are answered in time.",
            O_GOOD_DEADLINE,
            grouped(u128::from(o_dl.intime)),
            percent(o_dl.intime_share()),
            grouped(u128::from(o_dl.refused + o_dl.expired)),
            tidy(o_dl.recover.unwrap_or(f64::NAN), 2),
            O_GOOD_DEADLINE + 10,
            grouped(u128::from(o_dl_late.late)),
            b_lo,
            b_hi,
            b_lo.saturating_sub(1),
            percent(below.intime_share()),
            grouped(u128::from(o_none.late)),
            grouped(u128::from(o_none.total())),
            percent(o_none.intime_share()),
            tidy(o_none.recover.unwrap_or(f64::NAN), 0),
        ),
    )
    .hint("A request answered within 150 ms waited at most 150 ms minus its work, and the longest work is 30 ms.")
    .text(
        r#"
**Retries multiply load.** A refused or failed request is often retried, and a retry is a new arrival, sent just when the server cannot carry the ones it has. Chapter 21 of the SRE book, "Handling Overload", sets two limits: "First, we implement a per-request retry budget of up to three attempts." "Secondly, we implement a per-client retry budget": a client tracks the share of its requests that are retries, and "A request will only be retried as long as this ratio is below 10%." Without that second limit, when most requests fail the load grows "to somewhere just below 3X"; with it, "just 1.1x". And the chapter retries at one layer only: "requests should only be retried at the layer immediately above the layer that is rejecting them", because "If multiple layers retried, we'd have a combinatorial explosion."

Chapter 22 says when: "Always use randomized exponential backoff when scheduling retries." After the k-th failure, wait a random time below base × 2ᵏ, capped. Without the randomness, clients refused together come back together, one second later, as a second burst. Drukte's clients, as the example's choice: at most 3 attempts, a base of 100 ms doubling to a cap of 2 s, and `Retry-After` honoured as the least wait.
"#,
    )
    .number(
        "amplify",
        "A planner's app makes up to 3 attempts at each request; the city's API gateway in front of Drukte makes up to 3 attempts at each request it forwards; Drukte's load balancer makes up to 3 attempts at each request it forwards to a replica. Every replica is refusing. How many requests reach the replicas for one tap in the app?",
        27.0,
        "requests",
        "3 × 3 × 3 = 27. Each of the app's 3 attempts reaches the gateway, which tries 3 times, and each of those reaches the load balancer, which tries 3 times: 3³ attempts at the bottom, from one person's tap, at the moment the replicas are least able to take them. This is the \"combinatorial explosion\" of the SRE book.

The tempting 9 (3 + 3 + 3, or one layer's 3 × 3) adds where the attempts multiply. The fix is to retry at one layer only, the one just above the replicas, and to make the others pass the refusal up: then a tap costs at most 3, and the per-client budget of 10% caps the extra load at 1.1 times in the bad case.",
    )
    .hint("Each attempt of a layer is a whole request to the layer below it.")
    .text(
        &format!(
            r#"
**Changing the model safely.** A new model or a new server can be wrong in ways the training gate did not see: a field read wrongly, a slower code path, a crash on one station. Two ways to find out with real requests before every user gets it:

- **Shadow**: each request also goes to the new version, whose answer is logged and compared but never returned. No user sees its mistakes; but the work doubles, so the shadow needs replicas of its own, outside the capacity plan.
- **Canary**: a share s of requests is answered by the new version, the rest by the old one. Users in that share see its mistakes, so s starts small.

Either way: how many requests before a worse error rate can be told from noise? Say Drukte's version in service fails 0.2% of requests (the example's choice, inside the 0.5% budget), and the change to catch is a doubling, to 0.4%. Test whether the new rate is higher, one-sided at 5% (A = 1.645 standard deviations), and ask to catch a real doubling 80% of the time (B = 0.842). With a share s of N requests at the new version, rates p₁ (new) and p₀ (old), and m = s p₁ + (1 − s) p₀ (the two sides' rate pooled), the normal approximation for two proportions gives

```
N = ( [ A √(m(1 − m)(1/s + 1/(1 − s)))  +  B √(p₁(1 − p₁)/s + p₀(1 − p₀)/(1 − s)) ] ÷ (p₁ − p₀) )²
```

Half and half, s = 0.5, needs {} requests, {} on each side: {} minutes at 50 a second. A smaller share takes longer, because the new side is the one that runs short. And look once: a test checked every minute and stopped at the first crossing of 1.645 raises false alarms well above 5%. Fix N first, then look.

**A rollback** is one pointer: publish `000126.json` naming version 124 again, after a version 125 that failed its canary, with the same create-if-absent step as any publication. The server takes the highest pointer, as always, and serves the old model within a minute. Nothing is overwritten, so the registry keeps the record of what was served when.
"#,
            grouped(c_half.needed().unwrap_or(0.0).ceil() as u128),
            grouped((c_half.needed().unwrap_or(0.0) / 2.0).ceil() as u128),
            tidy(c_half.minutes().unwrap_or(f64::NAN), 1),
        ),
    )
    .figure(
        fig("csrv-canary"),
        &format!(
            "A canary at Drukte's 50 requests a second: the share you set goes to the new version. From the two true error rates the figure computes the requests needed for a one-sided test at 5% with 80% power, and the minutes they take. Below, one run of {} minutes on a fixed sequence: the test's z after each minute, the line at 1.645, and the planned minute marked. It starts at a share of 2%, which needs {} minutes.",
            C_RUN_MINUTES,
            tidy(c_start.minutes().unwrap_or(f64::NAN), 0),
        ),
    )
    .goal(
        "canary",
        "With the old version at 0.2% errors and the new at 0.4%, find the smallest canary share, in whole per cent, that detects the doubling within 30 minutes by the calculation.",
        fig("csrv-canary"),
        "old=0.2&new=0.4&minutes_max=30&smallest=1",
        &format!(
            "{canary_best}%: {} requests in all, {} of them at the new version, in {} minutes. At {}% it takes {} minutes. Over those {} requests the new version should fail about {} times, and the old would have failed about {} times on as many: the test tells about 17 errors from about 9, which is why it needs thousands of requests for a rate of a few in a thousand.

In this run, at minute {}, z is {}: {}. One run is one draw. With 80% power, one canary in five that is truly twice as bad passes this test, so a canary is a check against large mistakes, not proof of a small one.",
            grouped(c_best.needed().unwrap_or(0.0).ceil() as u128),
            grouped((c_best.needed().unwrap_or(0.0) * f64::from(canary_best) / 100.0).ceil() as u128),
            tidy(c_best.minutes().unwrap_or(f64::NAN), 1),
            canary_best - 1,
            tidy(c_before.minutes().unwrap_or(f64::NAN), 1),
            grouped((c_best.needed().unwrap_or(0.0) * f64::from(canary_best) / 100.0).ceil() as u128),
            tidy(c_best.needed().unwrap_or(0.0) * f64::from(canary_best) / 100.0 * 0.004, 0),
            tidy(c_best.needed().unwrap_or(0.0) * f64::from(canary_best) / 100.0 * 0.002, 0),
            c_best.planned_minute().unwrap_or(0),
            tidy(c_best.z_at(c_best.planned_minute().unwrap_or(1)), 2),
            if c_best.z_at(c_best.planned_minute().unwrap_or(1)) >= C_Z_ALPHA {
                "detected"
            } else {
                "not detected"
            },
        ),
    )
    .hint("Raise the share a percent at a time and read the minutes; the requests the new side needs barely change.")
    .text(
        r#"
**Training-serving skew.** The model was fitted on hours of the week computed by the training job. If the server computes them another way, it answers with another hour's average, and nothing reports an error. Amsterdam's clock makes this easy to get wrong. Directive 2000/84/EC: "the summer-time period shall begin, in every Member State, at 1.00 a.m., Greenwich Mean Time, on the last Sunday in March", and "shall end, in every Member State, at 1.00 a.m., Greenwich Mean Time, on the last Sunday in October". In 2026 those are 29 March and 25 October. On 29 March the local hour 02:00 does not happen; on 25 October it happens twice. So: one function, in a crate both programs use.

```rust
/// Hour of the week in Amsterdam, Monday 00:00 = 0, from seconds since
/// 1970-01-01 00:00 UTC. Training and serving both call this one.
pub fn hour_of_week(utc: i64) -> u32 {
    let local = utc + if summer_time(utc) { 7200 } else { 3600 };
    let day = local.div_euclid(86_400);
    let weekday = (day + 3).rem_euclid(7); // 1970-01-01 was a Thursday
    (weekday * 24 + local.rem_euclid(86_400) / 3600) as u32
}

/// EU summer time: from 01:00 UTC on the last Sunday of March to
/// 01:00 UTC on the last Sunday of October.
fn summer_time(utc: i64) -> bool {
    let year = year_of_day(utc.div_euclid(86_400));
    let start = last_sunday(year, 3) * 86_400 + 3600;
    let end = last_sunday(year, 10) * 86_400 + 3600;
    (start..end).contains(&utc)
}
```

`year_of_day` and `last_sunday` are plain calendar arithmetic on day numbers. The test pins the awkward instants, each checked against Python's `zoneinfo` for Europe/Amsterdam: 2026-03-29 00:30 UTC is hour 145 and 01:30 UTC hour 147, so Sunday 02:00, hour 146, is skipped; on 2026-10-25, 00:30 and 01:30 UTC are both hour 146. The training job counts the hours of each key with the same function, so on 25 October key 146 counts two hours and its average stays right.
"#,
    )
    .choice(
        "skew",
        "Monday 14 December 2026 at 08:00 in Amsterdam is 07:00 UTC. The training job uses `hour_of_week`; a server written in a hurry takes the hour of the week from the UTC time itself. For a request for that hour, which average does the hurried server answer with?",
        &[
            "Monday 07:00's: an hour early, and two hours early in summer",
            "Monday 08:00's: the timestamp names the same instant, so the hour is the same",
            "Monday 09:00's: an hour late",
            "None: the server refuses a time given in UTC",
        ],
        0,
        "The hurried server reads hour 7 from 07:00 UTC; the model's key 7 holds the average of Monday 07:00 in Amsterdam, because training computed keys in local time. In winter every answer is an hour early, in summer two, and on a Monday morning that is the difference between the hour before the peak and the peak itself.

The instant is the same, which is the tempting answer's point; the key is not, because a key is a local hour. Nothing fails, no error is counted, and the held-out error of training cannot see it, because training never runs the server's code. Only one function used by both, with a test at the clock changes, prevents it.",
    )
    .text(
        &format!(
            r#"
**Measuring it.** The design's plan: open-loop 50 requests a second for 10 minutes, after a minute of warm-up. **Open loop** means requests are sent on a schedule, whether or not earlier ones were answered: 33 000 requests, and the test takes 11 minutes whatever the server does. A **closed-loop** tester sends a connection's next request only when its last is answered, so when the server stalls, the tester stalls with it, and the requests real clients would have sent meanwhile, the ones that would have waited, are never measured. Gil Tene calls this **coordinated omission**. The README of wrk2, his constant-throughput version of Will Glozer's wrk: "Since each connection will only begin to send a request after receiving a response, high latency responses result in the load generator coordinating with the server to avoid measurement during high latency periods." wrk2 instead measures "from the time the transmission should have occurred according to the constant throughput configured for the run." The percentiles it reports are what the lesson "Latency, throughput and the percentiles that matter" of "Inference serving" is named for.

A computed example. A server answers every request in exactly 10 ms, except that it stalls for 5 s, 50 s into a 100 s test. A closed-loop tester with one connection sends {} requests: all but one take 10 ms, one takes {} s, and its 99th percentile is {} ms. The server looks excellent. An open-loop tester sends one request every 20 ms, {} in all, whatever happens.
"#,
            grouped(o_closed.0 as u128),
            tidy(f64::from(o_closed.2) / 1000.0, 2),
            o_closed.1,
            grouped(o_open.0 as u128),
        ),
    )
    .about(
        "omission",
        "What 99th percentile does the open-loop tester report, in seconds?",
        f64::from(o_open.1) / 1000.0,
        0.02,
        "s",
        &format!(
            "The request sent at 50.00 s waits for the end of the stall at 55.00 and takes 5.01 s. Each one after it was sent 20 ms later and starts only 10 ms later, as the server works through the backlog at twice the arrival rate, so each takes 10 ms less: 5.01, 5.00, 4.99 and so on. {} requests take over 200 ms, {} of all. The 99th percentile is the time that 99% of the {} do not exceed: 50 requests, 1%, take longer, so it is the 51st slowest, 5.01 − 50 × 0.01 = {} s.

Same server, same stall: the closed-loop tester reported {} ms. It measured {} requests in 100 s instead of {}, and the ones it left out are exactly the slow ones.",
            grouped(o_open.2 as u128),
            percent(o_open.2 as f64 / o_open.0 as f64),
            grouped(o_open.0 as u128),
            tidy(f64::from(o_open.1) / 1000.0, 2),
            o_closed.1,
            grouped(o_closed.0 as u128),
            grouped(o_open.0 as u128),
        ),
    )
    .hint("List the waiting times of the requests sent during the stall, slowest first; they fall by 10 ms each.")
    .text(
        "**What you can do now**

- Spend a latency objective stage by stage, and say which part is work and which is waiting.
- Compute utilisation, and the mean and 99th percentile of an M/M/1 queue, and say why the target utilisation comes from the objective.
- Compare one shared queue with separate ones by Erlang's C formula, and say what variable work costs by the Pollaczek–Khinchine formula.
- Plan replicas for a peak with one spare, checked with one replica gone, and price them in machines.
- Choose a queue bound or a deadline so that overload is refused with 503 and `Retry-After` instead of answered late, and bound retries with budgets and backoff with jitter.
- Size a canary by a two-proportion calculation, and roll back with one pointer.
- Keep training and serving in step with one tested function, and measure latency with an open-loop test that coordinated omission cannot fool.

Now write the serving section of your own design document: the budget of a request, the server's capacity measured and planned with N + 1, its behaviour under overload, its rollout and rollback, the function it shares with training, and the load test with its rate, duration and failure line.

Next: operations.",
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
    if !value.is_finite() {
        return "no limit".to_owned();
    }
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
    if pc >= 10.0 {
        format!("{}%", tidy(pc, 1))
    } else if pc >= 0.01 {
        format!("{}%", tidy(pc, 2))
    } else if p > 0.0 {
        "under 0.01%".to_owned()
    } else {
        "0%".to_owned()
    }
}

/// A count of bytes in decimal units: "268.8 kB".
fn size(count: f64) -> String {
    const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
    let mut value = count;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    format!("{} {}", tidy(value, 1), UNITS[unit])
}

/// The index of the first smallest value: the next free server.
fn first_free(free: &[f64]) -> usize {
    let mut best = 0;
    for (i, f) in free.iter().enumerate() {
        if *f < free[best] {
            best = i;
        }
    }
    best
}

/// The `num`/`den` quantile of sorted values: the smallest value that at
/// least that share of them do not exceed.
fn quantile(sorted: &[f64], num: usize, den: usize) -> f64 {
    let k = (sorted.len() * num).div_ceil(den).max(1);
    sorted[k - 1]
}

/// "1 server", "3 servers".
fn servers_text(c: u32) -> String {
    if c == 1 {
        "1 server".to_owned()
    } else {
        format!("{c} servers")
    }
}

/// Milliseconds as shown in a drawing: "92 ms", or "no limit".
fn ms(value: f64) -> String {
    if value.is_finite() {
        format!("{} ms", tidy(value, 0))
    } else {
        "no limit".to_owned()
    }
}

// The queue.

/// Requests the simulation pushes through.
const Q_N: usize = 100_000;
/// The most servers, and the highest rate on offer.
const Q_MAX_SERVERS: u32 = 4;
const Q_MAX_RATE: u32 = 190;
/// The milliseconds the chart spans, and the rates.
const Q_TOP_MS: f64 = 400.0;
const Q_TOP_RATE: f64 = 200.0;

/// What a simulation measured, in ms.
#[derive(Clone, Copy, Debug)]
struct QRun {
    p50: f64,
    p99: f64,
}

/// c servers sharing one queue, and the rate of arrivals.
#[derive(Clone, Debug)]
pub struct Queue {
    servers: u32,
    rate: u32,
    run: QRun,
}

impl Queue {
    pub fn new(spec: &FigureSpec) -> Self {
        Self::with(
            stop(spec.number("servers", 1.0), 1, Q_MAX_SERVERS),
            stop(spec.number("rate", 10.0), 1, Q_MAX_RATE),
        )
    }

    fn with(servers: u32, rate: u32) -> Self {
        Self {
            servers,
            rate,
            run: Self::simulate(servers, rate),
        }
    }

    /// Every request through the queue: arrival gaps and work from the
    /// fixed sequence, each request to the first server free.
    fn simulate(servers: u32, rate: u32) -> QRun {
        let lam = f64::from(rate);
        let mut t = 0.0;
        let mut free = vec![0.0_f64; servers as usize];
        let mut times = Vec::with_capacity(Q_N);
        for i in 0..Q_N as u64 {
            t += -(1.0 - unit(2 * i)).ln() / lam;
            let work = -(1.0 - unit(2 * i + 1)).ln() / MU;
            let k = first_free(&free);
            let start = t.max(free[k]);
            free[k] = start + work;
            times.push((free[k] - t) * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        QRun {
            p50: quantile(&times, 1, 2),
            p99: quantile(&times, 99, 100),
        }
    }

    /// The highest whole rate whose simulated 99th percentile meets the
    /// share, searched from the formula's answer.
    fn highest(servers: u32) -> u32 {
        let ok = |r: u32| Self::simulate(servers, r).p99 <= SHARE_MS + 1e-9;
        let mut r = (1..Q_MAX_RATE)
            .take_while(|r| mmc_quantile_ms(servers, f64::from(*r), 0.99) <= SHARE_MS)
            .last()
            .unwrap_or(1);
        while r < Q_MAX_RATE && ok(r + 1) {
            r += 1;
        }
        while r > 1 && !ok(r) {
            r -= 1;
        }
        r
    }

    fn lam(&self) -> f64 {
        f64::from(self.rate)
    }

    fn utilisation(&self) -> f64 {
        self.lam() / (f64::from(self.servers) * MU)
    }

    fn formula_p99(&self) -> f64 {
        mmc_quantile_ms(self.servers, self.lam(), 0.99)
    }

    fn formula_p50(&self) -> f64 {
        mmc_quantile_ms(self.servers, self.lam(), 0.5)
    }
}

impl Figure for Queue {
    fn size(&self) -> (u32, u32) {
        (400, 322)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let c = self.servers;
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "{} at {} a second: each busy {}",
                servers_text(c),
                self.rate,
                if self.utilisation() < 1.0 {
                    percent(self.utilisation())
                } else {
                    "all the time".to_owned()
                }
            ),
        );
        // The queue and the servers.
        svg.text((8.0, 50.0), "lf-small", "arrivals");
        svg.text(
            (8.0, 65.0),
            "lf-small lf-muted",
            &format!("{} /s", self.rate),
        );
        svg.arrow((62.0, 56.0), (92.0, 56.0), "lf-line");
        svg.rect((94.0, 38.0, 110.0, 36.0), 5.0, "lf-c1");
        svg.text((149.0, 60.0), "lf-mid lf-small", "one queue");
        svg.arrow((206.0, 56.0), (232.0, 56.0), "lf-line");
        svg.text(
            (314.0, 34.0),
            "lf-mid lf-small lf-muted",
            "servers, 50 /s each",
        );
        let gap = 6.0;
        let w = (156.0 - gap * f64::from(c - 1)) / f64::from(c);
        for k in 0..c {
            let x = 236.0 + (w + gap) * f64::from(k);
            svg.rect((x, 42.0, w, 28.0), 4.0, "lf-c2");
            svg.text((x + w / 2.0, 60.0), "lf-mid lf-small", &(k + 1).to_string());
        }
        // The chart.
        let (l, r, top, base) = (44.0, 392.0, 96.0, 256.0);
        let x_of = |rate: f64| l + (r - l) * rate / Q_TOP_RATE;
        let y_of = |v: f64| base - (base - top) * v.min(Q_TOP_MS) / Q_TOP_MS;
        svg.line((l, base), (r, base), "lf-rule");
        svg.line((l, top), (l, base), "lf-rule");
        for tick in [0.0, 50.0, 100.0, 150.0, 200.0] {
            // The last label ends at the chart's edge, inside the figure.
            let (x, class) = if tick == 200.0 {
                (r + 2.0, "lf-end lf-small")
            } else {
                (x_of(tick), "lf-mid lf-small")
            };
            svg.text((x, base + 14.0), class, &tidy(tick, 0));
        }
        svg.text(
            (r, base + 30.0),
            "lf-end lf-small lf-muted",
            "arrivals a second",
        );
        svg.text((l - 4.0, base), "lf-end lf-small", "0");
        svg.text((l - 4.0, top + 4.0), "lf-end lf-small", "400");
        let yb = y_of(SHARE_MS);
        svg.line((l, yb), (r, yb), "lf-bad-line lf-dash");
        svg.text((l - 4.0, yb + 4.0), "lf-end lf-small lf-bad", "150");
        svg.text(
            (l + 6.0, top + 12.0),
            "lf-small lf-muted",
            "99th percentile in ms, by the formula",
        );
        let mut d = String::new();
        let cap = f64::from(c) * MU;
        let mut rate = 1.0;
        while rate < cap {
            let v = mmc_quantile_ms(c, rate, 0.99);
            if v > Q_TOP_MS {
                break;
            }
            let cmd = if d.is_empty() { 'M' } else { 'L' };
            d.push_str(&format!("{cmd}{:.1} {:.1} ", x_of(rate), y_of(v)));
            rate += 1.0;
        }
        if !d.is_empty() {
            svg.path(d.trim_end(), "lf-none lf-accent-line");
        }
        let xr = x_of(self.lam());
        svg.line((xr, top), (xr, base), "lf-rule");
        if self.run.p99 <= Q_TOP_MS {
            svg.circle((xr, y_of(self.run.p99)), 4.0, "lf-dot");
        } else {
            svg.text(
                (xr.min(r - 70.0).max(l + 70.0), top + 28.0),
                "lf-mid lf-small lf-bad",
                "simulated: off the chart",
            );
        }
        if self.utilisation() >= 1.0 {
            svg.text(
                (8.0, 296.0),
                "lf-small lf-bad",
                &format!(
                    "arrivals pass the capacity of {} a second: the queue grows",
                    tidy(cap, 0)
                ),
            );
            svg.text(
                (8.0, 314.0),
                "lf-small lf-muted",
                "without end, and the simulation's times with its length",
            );
        } else {
            svg.text(
                (8.0, 296.0),
                "lf-small",
                &format!(
                    "simulated (dot): median {}, 99th percentile {}",
                    ms(self.run.p50),
                    ms(self.run.p99)
                ),
            );
            svg.text(
                (8.0, 314.0),
                "lf-small lf-muted",
                &format!(
                    "formula: median {}, 99th percentile {}",
                    ms(self.formula_p50()),
                    ms(self.formula_p99())
                ),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "servers",
                "Servers",
                (1.0, f64::from(Q_MAX_SERVERS), 1.0),
                f64::from(self.servers),
                servers_text(self.servers),
            ),
            slider(
                "rate",
                "Arrivals",
                (1.0, f64::from(Q_MAX_RATE), 1.0),
                self.lam(),
                format!("{} a second", self.rate),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let mut changed = false;
        if let Some(v) = action.set("servers") {
            self.servers = stop(v, 1, Q_MAX_SERVERS);
            changed = true;
        }
        if let Some(v) = action.set("rate") {
            self.rate = stop(v, 1, Q_MAX_RATE);
            changed = true;
        }
        if changed {
            self.run = Self::simulate(self.servers, self.rate);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {} doing 20 ms of work on average and {} requests a second arriving, each server is busy {}; over {} simulated requests the median time in the system is {} and the 99th percentile {}, against {} by the formula, so the server's share of 150 ms is {}.",
            servers_text(self.servers),
            self.rate,
            percent(self.utilisation().min(1.0)),
            grouped(Q_N as u128),
            ms(self.run.p50),
            ms(self.run.p99),
            ms(self.formula_p99()),
            if self.run.p99 <= SHARE_MS {
                "met"
            } else {
                "broken"
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "servers" => is(want, f64::from(self.servers)),
            "rate" => is(want, self.lam()),
            "p99_max" => at_most(want, self.run.p99),
            "highest" => flag(
                want,
                self.run.p99 <= SHARE_MS + 1e-9
                    && (self.rate == Q_MAX_RATE
                        || Self::simulate(self.servers, self.rate + 1).p99 > SHARE_MS + 1e-9),
            ),
            _ => false,
        })
    }
}

// The capacity plan.

/// The most replicas drawn as boxes.
const K_DRAWN: u32 = 8;

/// A peak, a replica's capacity, a target utilisation, and a spare.
#[derive(Clone, Debug)]
pub struct Capacity {
    /// Requests a second.
    peak: u32,
    /// Requests a second one replica can do, busy all the time.
    cap: u32,
    /// Percent.
    target: u32,
    spare: bool,
}

impl Capacity {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            peak: stop(spec.number("peak", 50.0) / 5.0, 2, 40) * 5,
            cap: stop(spec.number("cap", 50.0) / 5.0, 2, 40) * 5,
            target: stop(spec.number("target", 70.0), 10, 100),
            spare: spec.number("spare", 1.0) > 0.5,
        }
    }

    /// Replicas the peak needs at the target: ⌈peak ÷ (target × cap)⌉.
    fn needed(&self) -> u32 {
        (self.peak * 100).div_ceil(self.target * self.cap)
    }

    fn replicas(&self) -> u32 {
        self.needed() + u32::from(self.spare)
    }

    /// Each replica's rate when `n` share the peak.
    fn each(&self, n: u32) -> f64 {
        f64::from(self.peak) / f64::from(n)
    }

    /// The 99th percentile with `n` replicas, in ms (infinite when none
    /// is left or they cannot keep up).
    fn p99(&self, n: u32) -> f64 {
        if n == 0 {
            f64::INFINITY
        } else {
            mm1_p99_ms(f64::from(self.cap), self.each(n))
        }
    }

    fn one_gone_ok(&self) -> bool {
        self.p99(self.replicas().saturating_sub(1)) <= SHARE_MS + 1e-9
    }

    /// Whether one replica fewer would still meet the share with one gone.
    fn fewer_would_do(&self) -> bool {
        let n = self.replicas();
        n >= 2 && self.p99(n - 2) <= SHARE_MS + 1e-9
    }

    fn line(&self, n: u32) -> String {
        if n == 0 {
            return "no replica left: every request fails".to_owned();
        }
        let each = self.each(n);
        let busy = each / f64::from(self.cap);
        if busy >= 1.0 {
            return format!(
                "each at {} /s, more than it can do: the queues grow",
                tidy(each, 1)
            );
        }
        let p = self.p99(n);
        format!(
            "each at {} /s, busy {}, 99th percentile {}: {}",
            tidy(each, 1),
            percent(busy),
            ms(p),
            if p <= SHARE_MS { "meets" } else { "breaks" }
        )
    }

    fn row(&self, svg: &mut Svg, y: f64, n: u32, gone: bool) {
        let total = n + u32::from(gone);
        let k = total.min(K_DRAWN);
        let gap = 6.0;
        let w = (384.0 - gap * f64::from(k - 1).max(0.0)) / f64::from(k.max(1));
        for i in 0..k {
            let x = 8.0 + (w + gap) * f64::from(i);
            let is_gone = gone && i == k - 1;
            let class = if is_gone { "lf-soft" } else { "lf-c1" };
            svg.rect((x, y, w, 34.0), 4.0, class);
            let label = if is_gone {
                "gone".to_owned()
            } else if w >= 60.0 {
                format!("replica {}", i + 1)
            } else {
                (i + 1).to_string()
            };
            svg.text((x + w / 2.0, y + 14.0), "lf-mid lf-small", &label);
            if !is_gone && n > 0 {
                let busy = (self.each(n) / f64::from(self.cap)).min(1.0);
                svg.text(
                    (x + w / 2.0, y + 28.0),
                    "lf-mid lf-small lf-muted",
                    &format!("{:.0}%", busy * 100.0),
                );
            }
        }
        if total > K_DRAWN {
            svg.text(
                (392.0, y - 4.0),
                "lf-end lf-small lf-muted",
                &format!("8 of {total} drawn"),
            );
        }
    }
}

impl Figure for Capacity {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let n = self.replicas();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "{} replicas: {} needed at {}% busy, plus {}",
                n,
                self.needed(),
                self.target,
                if self.spare { "1 spare" } else { "no spare" }
            ),
        );
        svg.text(
            (8.0, 36.0),
            "lf-small lf-muted",
            "normal running (replicas, how busy each)",
        );
        self.row(&mut svg, 42.0, n, false);
        svg.text((8.0, 92.0), "lf-small", &self.line(n));
        svg.text((8.0, 116.0), "lf-small lf-muted", "one replica gone");
        if n >= 1 {
            self.row(&mut svg, 122.0, n - 1, true);
        }
        svg.text((8.0, 172.0), "lf-small", &self.line(n.saturating_sub(1)));
        // The two percentiles against the share.
        let (l, r) = (78.0, 392.0);
        let x_of = |v: f64| l + (r - l) * v.min(Q_TOP_MS) / Q_TOP_MS;
        for (i, (name, value)) in [
            ("normal", self.p99(n)),
            ("one gone", self.p99(n.saturating_sub(1))),
        ]
        .iter()
        .enumerate()
        {
            let y = 190.0 + 24.0 * i as f64;
            svg.text((8.0, y + 13.0), "lf-small", name);
            svg.rect((l, y, r - l, 16.0), 3.0, "lf-box");
            let class = if *value <= SHARE_MS {
                "lf-fill-good"
            } else {
                "lf-fill-bad"
            };
            svg.rect((l, y, (x_of(*value) - l).max(1.0), 16.0), 3.0, class);
        }
        let xb = x_of(SHARE_MS);
        svg.line((xb, 184.0), (xb, 236.0), "lf-bad-line lf-dash");
        svg.text((xb, 252.0), "lf-mid lf-small lf-bad", "150 ms");
        svg.text((r, 252.0), "lf-end lf-small lf-muted", "400 ms");
        svg.text(
            (8.0, 280.0),
            "lf-small lf-muted",
            &format!("cost: {n} cores, on {n} machines so that one loss is one replica"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "peak",
                "Peak",
                (10.0, 200.0, 5.0),
                f64::from(self.peak),
                format!("{} requests/s", self.peak),
            ),
            slider(
                "cap",
                "One replica's capacity",
                (10.0, 200.0, 5.0),
                f64::from(self.cap),
                format!("{} requests/s", self.cap),
            ),
            slider(
                "target",
                "Target utilisation",
                (10.0, 100.0, 1.0),
                f64::from(self.target),
                format!("{}%", self.target),
            ),
            toggle("spare", "One replica spare (N + 1)", self.spare),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("peak") {
            self.peak = stop(v / 5.0, 2, 40) * 5;
        }
        if let Some(v) = action.set("cap") {
            self.cap = stop(v / 5.0, 2, 40) * 5;
        }
        if let Some(v) = action.set("target") {
            self.target = stop(v, 10, 100);
        }
        if action.pressed() == Some("spare") {
            self.spare = !self.spare;
        }
    }

    fn readout(&self) -> String {
        let n = self.replicas();
        format!(
            "A peak of {} requests a second on replicas of {} a second at a target of {}% needs {}, and with {} the plan has {}: in normal running {}; with one replica gone {}.",
            self.peak,
            self.cap,
            self.target,
            self.needed(),
            if self.spare { "one spare" } else { "no spare" },
            n,
            self.line(n),
            self.line(n.saturating_sub(1)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "peak" => is(want, f64::from(self.peak)),
            "cap" => is(want, f64::from(self.cap)),
            "target" => is(want, f64::from(self.target)),
            "spare" => flag(want, self.spare),
            "replicas" => is(want, f64::from(self.replicas())),
            "oneok" => flag(want, self.one_gone_ok()),
            "fewest" => flag(want, self.one_gone_ok() && !self.fewer_would_do()),
            _ => false,
        })
    }
}

// Overload.

/// Workers, rates a second, and the burst's minute, in seconds.
const O_WORKERS: usize = 2;
const O_BASE: f64 = 50.0;
const O_BURST: f64 = 150.0;
const O_FROM: f64 = 60.0;
const O_TO: f64 = 120.0;
const O_END: f64 = 240.0;
/// Seconds in one bar.
const O_BIN: f64 = 4.0;
/// Slider ends that mean "none".
const O_NONE_BOUND: u32 = 40;
const O_NONE_DEADLINE: u32 = 400;
/// The deadline the goal's explanation gives, ms.
const O_GOOD_DEADLINE: u32 = 120;

/// What a run counted.
#[derive(Clone, Debug)]
struct ORun {
    intime: u32,
    late: u32,
    /// At a full queue.
    refused: u32,
    /// At the deadline.
    expired: u32,
    /// Seconds after the burst until an arrival finds the queue empty.
    recover: Option<f64>,
    /// For each bar: in time, late, refused or expired.
    bins: Vec<[u32; 3]>,
}

impl ORun {
    fn total(&self) -> u32 {
        self.intime + self.late + self.refused + self.expired
    }

    fn intime_share(&self) -> f64 {
        f64::from(self.intime) / f64::from(self.total())
    }
}

/// Two workers, a burst, a queue bound and a deadline.
#[derive(Clone, Debug)]
pub struct Overload {
    /// Places in the queue; `O_NONE_BOUND` is no bound.
    bound: u32,
    /// Ms a request may wait; `O_NONE_DEADLINE` is none.
    deadline: u32,
    run: ORun,
}

impl Overload {
    pub fn new(spec: &FigureSpec) -> Self {
        Self::with(
            stop(
                spec.number("bound", f64::from(O_NONE_BOUND)),
                0,
                O_NONE_BOUND,
            ),
            stop(
                spec.number("deadline", f64::from(O_NONE_DEADLINE)) / 10.0,
                2,
                O_NONE_DEADLINE / 10,
            ) * 10,
        )
    }

    fn with(bound: u32, deadline: u32) -> Self {
        let mut o = Self {
            bound,
            deadline,
            run: ORun {
                intime: 0,
                late: 0,
                refused: 0,
                expired: 0,
                recover: None,
                bins: Vec::new(),
            },
        };
        o.run = o.run();
        o
    }

    /// The arrivals: (time, work), in seconds.
    fn arrivals() -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        let mut t = 0.0;
        let mut i = 0_u64;
        loop {
            let rate = if (O_FROM..O_TO).contains(&t) {
                O_BURST
            } else {
                O_BASE
            };
            t += -(1.0 - unit(1_000_003 + 2 * i)).ln() / rate;
            if t >= O_END {
                return out;
            }
            out.push((t, 0.010 + 0.020 * unit(1_000_004 + 2 * i)));
            i += 1;
        }
    }

    fn run(&self) -> ORun {
        let bound = (self.bound < O_NONE_BOUND).then_some(self.bound as usize);
        let deadline =
            (self.deadline < O_NONE_DEADLINE).then_some(f64::from(self.deadline) / 1000.0);
        let mut free = [0.0_f64; O_WORKERS];
        // When each request now in the queue leaves it.
        let mut queue: VecDeque<f64> = VecDeque::new();
        let mut out = ORun {
            intime: 0,
            late: 0,
            refused: 0,
            expired: 0,
            recover: None,
            bins: vec![[0; 3]; (O_END / O_BIN) as usize],
        };
        for (t, work) in Self::arrivals() {
            while queue.front().is_some_and(|f| *f <= t) {
                queue.pop_front();
            }
            if t >= O_TO && out.recover.is_none() && queue.is_empty() {
                out.recover = Some(t - O_TO);
            }
            let bin = ((t / O_BIN) as usize).min(out.bins.len() - 1);
            let k = first_free(&free);
            let start = t.max(free[k]);
            if start > t && bound.is_some_and(|b| queue.len() >= b) {
                out.refused += 1;
                out.bins[bin][2] += 1;
                continue;
            }
            if start > t {
                queue.push_back(start);
            }
            if deadline.is_some_and(|d| start - t > d) {
                out.expired += 1;
                out.bins[bin][2] += 1;
                continue;
            }
            free[k] = start + work;
            if free[k] - t <= SHARE_MS / 1000.0 + 1e-12 {
                out.intime += 1;
                out.bins[bin][0] += 1;
            } else {
                out.late += 1;
                out.bins[bin][1] += 1;
            }
        }
        out
    }

    fn goal_met(&self) -> bool {
        self.reached("late=0&intime_min=80&recover_max=10")
    }

    fn bound_text(&self) -> String {
        if self.bound >= O_NONE_BOUND {
            "no bound".to_owned()
        } else {
            format!("bound {}", self.bound)
        }
    }

    fn deadline_text(&self) -> String {
        if self.deadline >= O_NONE_DEADLINE {
            "no deadline".to_owned()
        } else {
            format!("deadline {} ms", self.deadline)
        }
    }

    fn recover_text(&self) -> String {
        match self.run.recover {
            Some(s) => format!("the queue is empty again {} s after the burst", tidy(s, 1)),
            None => "the queue does not empty before the end".to_owned(),
        }
    }
}

impl Figure for Overload {
    fn size(&self) -> (u32, u32) {
        (400, 304)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = &self.run;
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!("{}, {}", self.bound_text(), self.deadline_text()),
        );
        let (l, r, top, base) = (40.0, 392.0, 30.0, 196.0);
        let x_of = |t: f64| l + (r - l) * t / O_END;
        let top_count = 700.0;
        let y_len = |n: f64| (base - top) * n / top_count;
        svg.rect(
            (x_of(O_FROM), top, x_of(O_TO) - x_of(O_FROM), base - top),
            0.0,
            "lf-soft",
        );
        svg.text(
            ((x_of(O_FROM) + x_of(O_TO)) / 2.0, top + 12.0),
            "lf-mid lf-small",
            "burst 150 /s",
        );
        let w = (r - l) / run.bins.len() as f64;
        for (i, b) in run.bins.iter().enumerate() {
            let x = l + w * i as f64;
            let mut y = base;
            for (part, class) in [
                (b[0], "lf-fill-good"),
                (b[1], "lf-fill-warn"),
                (b[2], "lf-fill-bad"),
            ] {
                let h = y_len(f64::from(part));
                if h > 0.0 {
                    svg.rect((x + 0.5, y - h, (w - 1.0).max(0.5), h), 0.0, class);
                    y -= h;
                }
            }
        }
        svg.line((l, base), (r, base), "lf-rule");
        for tick in [0.0, 60.0, 120.0, 180.0, 240.0] {
            // The last label ends at the chart's edge, inside the figure.
            let (x, class) = if tick == 240.0 {
                (r + 2.0, "lf-end lf-small")
            } else {
                (x_of(tick), "lf-mid lf-small")
            };
            svg.text((x, base + 14.0), class, &format!("{} s", tidy(tick, 0)));
        }
        svg.text((l - 4.0, base), "lf-end lf-small", "0");
        svg.text(
            (l - 4.0, base - y_len(600.0) + 4.0),
            "lf-end lf-small",
            "600",
        );
        // The legend.
        for (i, (name, class)) in [
            ("in time", "lf-fill-good"),
            ("late", "lf-fill-warn"),
            ("refused", "lf-fill-bad"),
        ]
        .iter()
        .enumerate()
        {
            let x = 8.0 + 110.0 * i as f64;
            svg.rect((x, 222.0, 12.0, 12.0), 2.0, class);
            svg.text((x + 18.0, 232.0), "lf-small", name);
        }
        svg.text(
            (392.0, 232.0),
            "lf-end lf-small lf-muted",
            "requests per 4 s",
        );
        svg.text(
            (8.0, 256.0),
            "lf-small",
            &format!(
                "within 150 ms: {} ({}); answered later: {}",
                grouped(u128::from(run.intime)),
                percent(run.intime_share()),
                grouped(u128::from(run.late))
            ),
        );
        svg.text(
            (8.0, 274.0),
            "lf-small",
            &format!(
                "refused: {} at a full queue, {} at the deadline",
                grouped(u128::from(run.refused)),
                grouped(u128::from(run.expired))
            ),
        );
        svg.text((8.0, 292.0), "lf-small lf-muted", &self.recover_text());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "bound",
                "Queue bound",
                (0.0, f64::from(O_NONE_BOUND), 1.0),
                f64::from(self.bound),
                if self.bound >= O_NONE_BOUND {
                    "none".to_owned()
                } else {
                    format!("{} places", self.bound)
                },
            ),
            slider(
                "deadline",
                "Deadline for waiting",
                (20.0, f64::from(O_NONE_DEADLINE), 10.0),
                f64::from(self.deadline),
                if self.deadline >= O_NONE_DEADLINE {
                    "none".to_owned()
                } else {
                    format!("{} ms", self.deadline)
                },
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let mut changed = false;
        if let Some(v) = action.set("bound") {
            self.bound = stop(v, 0, O_NONE_BOUND);
            changed = true;
        }
        if let Some(v) = action.set("deadline") {
            self.deadline = stop(v / 10.0, 2, O_NONE_DEADLINE / 10) * 10;
            changed = true;
        }
        if changed {
            self.run = self.run();
        }
    }

    fn readout(&self) -> String {
        let run = &self.run;
        format!(
            "With {} and {}, of {} requests {} are answered within 150 ms ({}), {} later, and {} refused ({} at a full queue, {} at the deadline); {}.",
            self.bound_text(),
            self.deadline_text(),
            grouped(u128::from(run.total())),
            grouped(u128::from(run.intime)),
            percent(run.intime_share()),
            grouped(u128::from(run.late)),
            grouped(u128::from(run.refused + run.expired)),
            grouped(u128::from(run.refused)),
            grouped(u128::from(run.expired)),
            self.recover_text(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "late" => is(want, f64::from(self.run.late)),
            "intime_min" => at_least(want, self.run.intime_share() * 100.0),
            "recover_max" => self.run.recover.is_some_and(|s| at_most(want, s)),
            "bound" => is(want, f64::from(self.bound)),
            "deadline" => is(want, f64::from(self.deadline)),
            _ => false,
        })
    }
}

// The canary.

/// Requests a second, and minutes in the run.
const C_RATE: f64 = PEAK;
const C_RUN_MINUTES: u32 = 60;
/// One-sided 5% and 80% power, in standard deviations.
const C_Z_ALPHA: f64 = 1.644_853_626_951_472_2;
const C_Z_BETA: f64 = 0.841_621_233_572_914_3;

/// A canary share, the two true error rates, and one run.
#[derive(Clone, Debug)]
pub struct Canary {
    /// Percent of requests to the new version.
    share: u32,
    /// Error rates, in tenths of a percent.
    old: u32,
    new: u32,
    /// After each minute: (new requests, new errors, old requests, old
    /// errors), counted from the start.
    run: Vec<[u32; 4]>,
}

impl Canary {
    pub fn new(spec: &FigureSpec) -> Self {
        Self::with(
            stop(spec.number("share", 2.0), 1, 50),
            stop(spec.number("old", 0.2) * 10.0, 1, 10),
            stop(spec.number("new", 0.4) * 10.0, 1, 20),
        )
    }

    fn with(share: u32, old: u32, new: u32) -> Self {
        let mut c = Self {
            share,
            old,
            new,
            run: Vec::new(),
        };
        c.run = c.simulate();
        c
    }

    fn s(&self) -> f64 {
        f64::from(self.share) / 100.0
    }

    fn p0(&self) -> f64 {
        f64::from(self.old) / 1000.0
    }

    fn p1(&self) -> f64 {
        f64::from(self.new) / 1000.0
    }

    /// Requests in all for the test, or none when the new is not worse.
    fn needed(&self) -> Option<f64> {
        let (s, p0, p1) = (self.s(), self.p0(), self.p1());
        if p1 <= p0 {
            return None;
        }
        let pb = s * p1 + (1.0 - s) * p0;
        let a = C_Z_ALPHA * (pb * (1.0 - pb) * (1.0 / s + 1.0 / (1.0 - s))).sqrt();
        let b = C_Z_BETA * (p1 * (1.0 - p1) / s + p0 * (1.0 - p0) / (1.0 - s)).sqrt();
        Some(((a + b) / (p1 - p0)).powi(2))
    }

    fn minutes(&self) -> Option<f64> {
        self.needed().map(|n| n / (C_RATE * 60.0))
    }

    /// The smallest share, in whole per cent, that needs at most 30
    /// minutes.
    fn smallest(old: u32, new: u32) -> u32 {
        (1..=50)
            .find(|s| {
                Self::with(*s, old, new)
                    .minutes()
                    .is_some_and(|m| m <= 30.0)
            })
            .unwrap_or(50)
    }

    fn planned_minute(&self) -> Option<u32> {
        self.minutes()
            .map(|m| m.ceil() as u32)
            .filter(|m| *m <= C_RUN_MINUTES)
    }

    fn simulate(&self) -> Vec<[u32; 4]> {
        let per_minute = (C_RATE * 60.0) as u64;
        let (s, p0, p1) = (self.s(), self.p0(), self.p1());
        let mut counts = [0_u32; 4];
        let mut out = Vec::with_capacity(C_RUN_MINUTES as usize);
        for m in 0..u64::from(C_RUN_MINUTES) {
            for j in 0..per_minute {
                let i = m * per_minute + j;
                let canary = unit(7_000_001 + 2 * i) < s;
                let p = if canary { p1 } else { p0 };
                let error = unit(7_000_002 + 2 * i) < p;
                let side = if canary { 0 } else { 2 };
                counts[side] += 1;
                counts[side + 1] += u32::from(error);
            }
            out.push(counts);
        }
        out
    }

    /// The test's z after `minute` minutes of the run.
    fn z_at(&self, minute: u32) -> f64 {
        let Some([n1, e1, n0, e0]) = self.run.get(minute.max(1) as usize - 1).copied() else {
            return 0.0;
        };
        if n1 == 0 || n0 == 0 {
            return 0.0;
        }
        let (n1, e1, n0, e0) = (f64::from(n1), f64::from(e1), f64::from(n0), f64::from(e0));
        let pooled = (e1 + e0) / (n1 + n0);
        let den = (pooled * (1.0 - pooled) * (1.0 / n1 + 1.0 / n0)).sqrt();
        if den > 0.0 {
            (e1 / n1 - e0 / n0) / den
        } else {
            0.0
        }
    }

    fn plan_text(&self) -> String {
        match (self.needed(), self.minutes()) {
            (Some(n), Some(m)) => format!(
                "needs {} requests at the new version, {} in all: {} minutes",
                grouped((n * self.s()).ceil() as u128),
                grouped(n.ceil() as u128),
                tidy(m, 1)
            ),
            _ => "the new version is not worse: there is nothing to detect".to_owned(),
        }
    }

    fn run_text(&self) -> String {
        let minute = self.planned_minute().unwrap_or(C_RUN_MINUTES);
        let [n1, e1, n0, e0] = self.run[minute as usize - 1];
        let z = self.z_at(minute);
        format!(
            "run at minute {minute}: new {e1} errors in {}, old {e0} in {}; z = {}, {}",
            grouped(u128::from(n1)),
            grouped(u128::from(n0)),
            tidy(z, 2),
            if z >= C_Z_ALPHA {
                "detected"
            } else {
                "not detected"
            }
        )
    }
}

impl Figure for Canary {
    fn size(&self) -> (u32, u32) {
        (400, 312)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "canary {}%: old version {}% errors, new {}%",
                self.share,
                tidy(self.p0() * 100.0, 1),
                tidy(self.p1() * 100.0, 1)
            ),
        );
        svg.text((8.0, 36.0), "lf-small", &self.plan_text());
        let (l, r, top, base) = (40.0, 392.0, 54.0, 226.0);
        let (zlo, zhi) = (-2.0, 6.0);
        let x_of = |m: f64| l + (r - l) * m / f64::from(C_RUN_MINUTES);
        let y_of = |z: f64| base - (base - top) * (z.clamp(zlo, zhi) - zlo) / (zhi - zlo);
        svg.line((l, base), (r, base), "lf-rule");
        svg.line((l, top), (l, base), "lf-rule");
        svg.line((l, y_of(0.0)), (r, y_of(0.0)), "lf-rule lf-dash");
        svg.text((l - 4.0, y_of(0.0) + 4.0), "lf-end lf-small", "0");
        svg.line(
            (l, y_of(C_Z_ALPHA)),
            (r, y_of(C_Z_ALPHA)),
            "lf-bad-line lf-dash",
        );
        svg.text(
            (l - 4.0, y_of(C_Z_ALPHA) + 4.0),
            "lf-end lf-small lf-bad",
            "1.645",
        );
        svg.text((l + 6.0, top + 10.0), "lf-small lf-muted", "z of the run");
        for tick in [0.0, 15.0, 30.0, 45.0, 60.0] {
            // The last label ends at the chart's edge, inside the figure.
            let (x, class) = if tick == 60.0 {
                (r + 2.0, "lf-end lf-small")
            } else {
                (x_of(tick), "lf-mid lf-small")
            };
            svg.text((x, base + 14.0), class, &tidy(tick, 0));
        }
        svg.text((r, base + 30.0), "lf-end lf-small lf-muted", "minutes");
        let mut d = String::new();
        for m in 1..=C_RUN_MINUTES {
            let cmd = if d.is_empty() { 'M' } else { 'L' };
            d.push_str(&format!(
                "{cmd}{:.1} {:.1} ",
                x_of(f64::from(m)),
                y_of(self.z_at(m))
            ));
        }
        svg.path(d.trim_end(), "lf-none lf-accent-line");
        if let Some(m) = self.planned_minute() {
            let x = x_of(f64::from(m));
            svg.line((x, top), (x, base), "lf-line lf-dash");
            svg.circle((x, y_of(self.z_at(m))), 4.0, "lf-dot");
            let anchor = if x > 300.0 { "lf-end" } else { "" };
            svg.text(
                (x + if x > 300.0 { -4.0 } else { 4.0 }, top + 26.0),
                &format!("{anchor} lf-small"),
                "planned",
            );
        }
        // The run on two lines, its counts and then its z.
        let run = self.run_text();
        let (counts, z) = run.split_once("; ").unwrap_or((&run, ""));
        svg.text((8.0, 270.0), "lf-small", &format!("{counts};"));
        svg.text((8.0, 286.0), "lf-small", z);
        svg.text(
            (8.0, 304.0),
            "lf-small lf-muted",
            "one-sided at 5%, power 80%, 50 requests a second",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "share",
                "Canary share",
                (1.0, 50.0, 1.0),
                f64::from(self.share),
                format!("{}%", self.share),
            ),
            slider(
                "old",
                "Old version's errors",
                (0.1, 1.0, 0.1),
                self.p0() * 100.0,
                format!("{}%", tidy(self.p0() * 100.0, 1)),
            ),
            slider(
                "new",
                "New version's errors",
                (0.1, 2.0, 0.1),
                self.p1() * 100.0,
                format!("{}%", tidy(self.p1() * 100.0, 1)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let mut changed = false;
        if let Some(v) = action.set("share") {
            self.share = stop(v, 1, 50);
            changed = true;
        }
        if let Some(v) = action.set("old") {
            self.old = stop(v * 10.0, 1, 10);
            changed = true;
        }
        if let Some(v) = action.set("new") {
            self.new = stop(v * 10.0, 1, 20);
            changed = true;
        }
        if changed {
            self.run = self.simulate();
        }
    }

    fn readout(&self) -> String {
        format!(
            "A canary of {}% with the old version failing {}% and the new {}% {} at 50 requests a second; in the fixed run, {}.",
            self.share,
            tidy(self.p0() * 100.0, 1),
            tidy(self.p1() * 100.0, 1),
            self.plan_text(),
            self.run_text(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "share" => is(want, f64::from(self.share)),
            "old" => is(want, self.p0() * 100.0),
            "new" => is(want, self.p1() * 100.0),
            "minutes_max" => self.minutes().is_some_and(|m| at_most(want, m)),
            "smallest" => flag(
                want,
                self.minutes().is_some_and(|m| m <= 30.0)
                    && (self.share == 1
                        || Self::with(self.share - 1, self.old, self.new)
                            .minutes()
                            .is_none_or(|m| m > 30.0)),
            ),
            _ => false,
        })
    }
}

// Coordinated omission, in whole milliseconds.

/// The test, the work and the stall, in ms.
const M_END: u32 = 100_000;
const M_WORK: u32 = 10;
const M_STALL: (u32, u32) = (50_000, 55_000);
/// The open-loop tester's gap between requests, ms.
const M_GAP: u32 = 20;

/// When the server can start a request that is ready at `t`.
fn m_start(t: u32) -> u32 {
    if (M_STALL.0..M_STALL.1).contains(&t) {
        M_STALL.1
    } else {
        t
    }
}

/// The 99th percentile of whole milliseconds.
fn m_p99(mut times: Vec<u32>) -> u32 {
    times.sort_unstable();
    let k = (times.len() * 99).div_ceil(100).max(1);
    times[k - 1]
}

/// A closed-loop tester with one connection: (requests, 99th percentile
/// ms, longest ms).
fn omission_closed() -> (usize, u32, u32) {
    let mut t = 0;
    let mut times = Vec::new();
    while t < M_END {
        let end = m_start(t) + M_WORK;
        times.push(end - t);
        t = end;
    }
    let longest = times.iter().copied().max().unwrap_or(0);
    (times.len(), m_p99(times), longest)
}

/// An open-loop tester, one request every `M_GAP` ms: (requests, 99th
/// percentile ms, requests over 200 ms).
fn omission_open() -> (usize, u32, usize) {
    let mut free = 0;
    let mut times = Vec::new();
    let mut sent = 0;
    while sent < M_END {
        let start = m_start(sent.max(free));
        free = start + M_WORK;
        times.push(free - sent);
        sent += M_GAP;
    }
    let over = times.iter().filter(|t| **t > 200).count();
    (times.len(), m_p99(times), over)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, RwLock};

    use learn_types::{Answer, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("capstone.serving.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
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

    #[test]
    fn the_lesson_keeps_the_shape_it_promises() {
        let lesson = serving();
        assert_eq!(lesson.id, "capstone.serving");
        assert_eq!(lesson.title, "The serving path");
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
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
            [
                "csrv-queue",
                "csrv-capacity",
                "csrv-overload",
                "csrv-canary"
            ]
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
        assert!(body.ends_with("Next: operations."));
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let lesson = serving();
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
            "behavior",
            "center ",
            "analyze",
            "organize",
            "meter ",
            "optimize",
            "artifact",
            "utilization",
        ] {
            assert!(!all.contains(american), "{american}");
        }
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        // Stage three by its titles in the map only.
        for title in [
            "the lesson \"Queues, admission and backpressure\" of \"Inference serving\"",
            "the lesson \"Load testing and capacity planning\" of \"Inference serving\"",
            "the lesson \"Latency, throughput and the percentiles that matter\" of \"Inference serving\"",
        ] {
            assert!(all.contains(title), "{title}");
        }
        assert!(!all.contains("NaN") && !all.contains("no limit"));
    }

    #[test]
    fn the_formulas_give_the_lesson_its_numbers() {
        assert!((ln100() - 4.605_170).abs() < 1e-6);
        assert!((mm1_p99_ms(50.0, 40.0) - 460.517).abs() < 1e-3);
        assert!((mm1_mean_ms(50.0, 40.0) - 100.0).abs() < 1e-9);
        assert!((mm1_max_rate() - 19.299).abs() < 1e-3);
        assert!((mm1_p99_ms(50.0, 30.0) - 230.26).abs() < 0.01);
        // Erlang C for two servers at a = 1 is a third.
        assert!((erlang_c(2, 1.0) - 1.0 / 3.0).abs() < 1e-12);
        assert!((erlang_c(1, 0.6) - 0.6).abs() < 1e-12);
        // One server: the M/M/c tail is the M/M/1 exponential.
        for lam in [10.0, 25.0, 40.0] {
            assert!((mmc_quantile_ms(1, lam, 0.99) - mm1_p99_ms(MU, lam)).abs() < 1e-6);
            assert!((mmc_mean_ms(1, lam) - mm1_mean_ms(MU, lam)).abs() < 1e-9);
        }
        assert!((mmc_mean_ms(2, 50.0) - 26.667).abs() < 1e-3);
        assert_eq!(tidy(mmc_quantile_ms(2, 50.0, 0.99), 0), "113");
        assert_eq!(tidy(mm1_p99_ms(MU, 25.0), 0), "184");
        assert!((pk_wait_ms(0.6, 20.0, 0.0) - 15.0).abs() < 1e-9);
        assert!((pk_wait_ms(0.6, 20.0, 1.0) - 30.0).abs() < 1e-9);
        assert!((pk_wait_ms(0.6, 20.0, 4.0) - 75.0).abs() < 1e-9);
        assert_eq!(size(67_200.0 * 4.0), "268.8 kB");
        let lesson = serving();
        assert_eq!(asked(&lesson, "busy"), 60.0);
        assert!((asked(&lesson, "p99") - 460.517).abs() < 1e-3);
        assert_eq!(asked(&lesson, "amplify"), 27.0);
        let text = words(&lesson);
        for shown in [
            "10     0.2        25 ms      115 ms",
            "45     0.9       200 ms      921 ms",
            "19.3 a second, 38.6% busy",
            "a mean of 26.7 ms and a 99th percentile of 113 ms",
            "40 ms and 184 ms",
            "waits 15 ms, exponential work (C² = 1) 30 ms",
            "268.8 kB",
        ] {
            assert!(text.contains(shown), "{shown}");
        }
    }

    #[test]
    fn the_simulation_agrees_with_the_formula() {
        for (c, lam) in [
            (1, 10),
            (1, 19),
            (1, 30),
            (2, 50),
            (2, 66),
            (3, 100),
            (4, 120),
        ] {
            let run = Queue::simulate(c, lam);
            let p99 = mmc_quantile_ms(c, f64::from(lam), 0.99);
            let p50 = mmc_quantile_ms(c, f64::from(lam), 0.5);
            assert!(
                (run.p99 - p99).abs() / p99 < 0.04,
                "{c} {lam}: {} against {p99}",
                run.p99
            );
            assert!(
                (run.p50 - p50).abs() / p50 < 0.04,
                "{c} {lam}: {} against {p50}",
                run.p50
            );
        }
    }

    #[test]
    fn the_highest_rates_are_those_the_text_gives() {
        assert_eq!(Queue::highest(1), 19);
        assert_eq!(Queue::highest(2), 66);
        assert!(Queue::simulate(2, 38).p99 < SHARE_MS);
        let text = words(&serving());
        assert!(text.contains("19 a second: the simulation's 99th percentile"));
        assert!(text.contains("The highest rate that meets 150 ms is 66"));
        assert!(text.contains("two M/M/1 queues at 33 a second each"));
        assert!(text.contains("= 271 ms"));
    }

    #[test]
    fn the_onerate_goal_is_reached_at_nineteen() {
        let lesson = serving();
        let (mut f, want) = goal(&lesson, "onerate");
        assert!(!f.reached(&want));
        f.act(&set("rate", 20.0));
        assert!(!f.reached(&want));
        f.act(&set("rate", 18.0));
        assert!(!f.reached(&want), "18 is not the highest");
        f.act(&set("rate", 19.0));
        assert!(f.reached(&want));
        f.act(&set("servers", 2.0));
        assert!(!f.reached(&want));
        assert!(told(f.as_ref()).contains("met"));
        let drawn = picture(f.as_ref());
        for part in [
            "one queue",
            "servers, 50 /s each",
            "arrivals",
            "150",
            "by the formula",
            "simulated (dot)",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        let over = Queue::with(1, 60);
        assert!(picture(&over).contains("the queue grows"));
        assert!(told(&over).contains("broken"));
    }

    #[test]
    fn the_capacity_plan_needs_four() {
        let lesson = serving();
        let (mut f, want) = goal(&lesson, "plan");
        assert!(!f.reached(&want));
        f.act(&set("target", 50.0));
        assert!(!f.reached(&want));
        f.act(&set("target", 33.0));
        assert!(!f.reached(&want), "five is not the fewest");
        f.act(&set("target", 40.0));
        assert!(f.reached(&want));
        for t in 34..=49 {
            f.act(&set("target", f64::from(t)));
            assert!(f.reached(&want), "{t}");
        }
        f.act(&press("spare"));
        assert!(!f.reached(&want));
        let plan = Capacity {
            peak: 50,
            cap: 50,
            target: 40,
            spare: true,
        };
        assert_eq!(plan.needed(), 3);
        assert_eq!(plan.replicas(), 4);
        let drawn = picture(&plan);
        for part in [
            "normal running",
            "one replica gone",
            "gone",
            "150 ms",
            "cost: 4 cores",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert!(told(&plan).contains("with one replica gone each at 16.7 /s"));
        // The bigger city of the question.
        assert_eq!(asked(&lesson, "replicas"), 5.0);
        let big = Capacity {
            peak: 120,
            cap: 50,
            target: 60,
            spare: true,
        };
        assert_eq!(big.replicas(), 5);
        assert!(big.p99(5) > SHARE_MS && big.p99(4) > SHARE_MS);
        let spec = question(&lesson, "replicas")
            .figure
            .clone()
            .expect("a figure");
        assert!(told(figure(&spec).expect("it exists").as_ref()).contains("the plan has 5"));
    }

    #[test]
    fn the_overload_goal_needs_a_limit() {
        let none = Overload::with(O_NONE_BOUND, O_NONE_DEADLINE).run;
        assert_eq!(none.total(), 18_168);
        assert_eq!(none.late, 12_183);
        assert!(none.recover.is_some_and(|s| s > 60.0));
        let dl = Overload::with(O_NONE_BOUND, O_GOOD_DEADLINE).run;
        assert_eq!(dl.late, 0);
        assert!(dl.intime_share() > 0.8);
        assert!(Overload::with(O_NONE_BOUND, O_GOOD_DEADLINE + 10).run.late > 0);
        let lesson = serving();
        let (mut f, want) = goal(&lesson, "nolate");
        assert!(!f.reached(&want));
        f.act(&set("deadline", 200.0));
        assert!(!f.reached(&want));
        f.act(&set("deadline", 120.0));
        assert!(f.reached(&want));
        f.act(&set("deadline", 400.0));
        f.act(&set("bound", 8.0));
        assert!(f.reached(&want));
        f.act(&set("bound", 2.0));
        assert!(!f.reached(&want), "too few in time");
        f.act(&set("bound", 0.0));
        assert!(!f.reached(&want));
        let drawn = picture(f.as_ref());
        for part in [
            "burst 150 /s",
            "in time",
            "late",
            "refused",
            "within 150 ms",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert!(told(f.as_ref()).contains("bound 0"));
        let text = words(&lesson);
        assert!(text.contains("A deadline of 120 ms does it"));
        assert!(text.contains("With neither, 12 183 of 18 168 requests are answered late"));
        assert!(text.contains("from 3 to 9 places"));
    }

    #[test]
    fn the_canary_needs_five_per_cent() {
        assert_eq!(Canary::smallest(2, 4), 5);
        let c = Canary::with(5, 2, 4);
        assert_eq!(c.needed().map(f64::ceil), Some(85_899.0));
        assert!(c.minutes().is_some_and(|m| (m - 28.63).abs() < 0.01));
        assert!(Canary::with(4, 2, 4).minutes().is_some_and(|m| m > 30.0));
        let half = Canary::with(50, 2, 4);
        assert_eq!(half.needed().map(f64::ceil), Some(18_490.0));
        assert!(Canary::with(5, 4, 4).needed().is_none());
        // The run counts every request once.
        let last = c.run[C_RUN_MINUTES as usize - 1];
        assert_eq!(last[0] + last[2], 180_000);
        let share = f64::from(last[0]) / 180_000.0;
        assert!((share - 0.05).abs() < 0.003, "{share}");
        let lesson = serving();
        let (mut f, want) = goal(&lesson, "canary");
        assert!(!f.reached(&want));
        f.act(&set("share", 6.0));
        assert!(!f.reached(&want), "6 is not the smallest");
        f.act(&set("share", 5.0));
        assert!(f.reached(&want));
        f.act(&set("new", 0.6));
        assert!(!f.reached(&want));
        let drawn = picture(&c);
        for part in [
            "1.645",
            "planned",
            "z of the run",
            "minutes",
            "run at minute 29",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        let text = words(&lesson);
        assert!(text.contains("needs 18 490 requests, 9 245 on each side: 6.2 minutes"));
        assert!(text.contains(
            "5%: 85 899 requests in all, 4 295 of them at the new version, in 28.6 minutes"
        ));
    }

    #[test]
    fn coordinated_omission_hides_the_stall() {
        let (n, p99, longest) = omission_closed();
        assert_eq!(p99, 10);
        assert_eq!(longest, 5010);
        assert!((9_000..10_000).contains(&n), "{n}");
        let (sent, p99, over) = omission_open();
        assert_eq!(sent, 5_000);
        assert_eq!(over, 481);
        assert_eq!(p99, 4510);
        let lesson = serving();
        assert!((asked(&lesson, "omission") - 4.51).abs() < 1e-9);
        // The design's plan: 11 minutes at 50 a second.
        assert_eq!(11 * 60 * 50, 33_000);
    }

    // The code the lesson shows, compiled and tested here.

    /// Forecasts for 400 stations × 168 hours of the week, and their origin.
    #[derive(Debug)]
    struct Model {
        version: u32,
        snapshot: u64,
        checkins: Vec<f32>,
    }

    #[derive(Debug)]
    struct Current(RwLock<Arc<Model>>);

    impl Current {
        /// What a request uses: the model in service when it started.
        fn get(&self) -> Arc<Model> {
            Arc::clone(&self.0.read().unwrap())
        }

        /// The loader's swap: a whole model in, a whole model out.
        fn swap(&self, new: Model) {
            *self.0.write().unwrap() = Arc::new(new);
        }
    }

    #[test]
    fn a_request_keeps_the_model_it_started_with() {
        let model = |version| Model {
            version,
            snapshot: 1_577_895,
            checkins: vec![0.0; 400 * 168],
        };
        let current = Current(RwLock::new(Arc::new(model(123))));
        let running = current.get();
        current.swap(model(124));
        assert_eq!(running.version, 123);
        assert_eq!(current.get().version, 124);
        assert_eq!(running.snapshot, 1_577_895);
        assert_eq!(running.checkins.len(), 67_200);
    }

    /// Hour of the week in Amsterdam, Monday 00:00 = 0, from seconds since
    /// 1970-01-01 00:00 UTC. Training and serving both call this one.
    fn hour_of_week(utc: i64) -> u32 {
        let local = utc + if summer_time(utc) { 7200 } else { 3600 };
        let day = local.div_euclid(86_400);
        let weekday = (day + 3).rem_euclid(7); // 1970-01-01 was a Thursday
        (weekday * 24 + local.rem_euclid(86_400) / 3600) as u32
    }

    /// EU summer time: from 01:00 UTC on the last Sunday of March to
    /// 01:00 UTC on the last Sunday of October.
    fn summer_time(utc: i64) -> bool {
        let year = year_of_day(utc.div_euclid(86_400));
        let start = last_sunday(year, 3) * 86_400 + 3600;
        let end = last_sunday(year, 10) * 86_400 + 3600;
        (start..end).contains(&utc)
    }

    /// Days since 1970-01-01 of a date (proleptic Gregorian).
    fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (month + 9) % 12;
        let doy = (153 * mp + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// The year of a day since 1970-01-01.
    fn year_of_day(days: i64) -> i64 {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        yoe + era * 400 + i64::from(mp >= 10)
    }

    /// The day since 1970-01-01 of the last Sunday of a month.
    fn last_sunday(year: i64, month: i64) -> i64 {
        let next = if month == 12 {
            days_from_civil(year + 1, 1, 1)
        } else {
            days_from_civil(year, month + 1, 1)
        };
        let last = next - 1;
        last - (last + 4).rem_euclid(7) // Sunday = 0
    }

    fn utc(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> i64 {
        days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60
    }

    #[test]
    fn the_hour_of_the_week_survives_the_clock_changes() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(utc(2026, 12, 14, 7, 0), 1_797_231_600);
        for (y, m, d) in [(2026, 3, 29), (2026, 10, 25), (2027, 3, 28), (2027, 10, 31)] {
            assert_eq!(last_sunday(y, m), days_from_civil(y, m, d));
        }
        for days in [0, 59, 365, 10_956, 20_819, 20_820, 21_184] {
            let y = year_of_day(days);
            assert!(days_from_civil(y, 1, 1) <= days && days < days_from_civil(y + 1, 1, 1));
        }
        // Each checked with Python's zoneinfo, Europe/Amsterdam.
        assert_eq!(hour_of_week(utc(2026, 12, 14, 7, 0)), 8);
        assert_eq!(hour_of_week(utc(2026, 3, 29, 0, 30)), 145);
        assert_eq!(hour_of_week(utc(2026, 3, 29, 1, 30)), 147);
        assert_eq!(hour_of_week(utc(2026, 10, 25, 0, 30)), 146);
        assert_eq!(hour_of_week(utc(2026, 10, 25, 1, 30)), 146);
        // The hurried server's hour: from UTC, an hour early in winter.
        let hurried = |t: i64| {
            ((t.div_euclid(86_400) + 3).rem_euclid(7) * 24 + t.rem_euclid(86_400) / 3600) as u32
        };
        assert_eq!(hurried(utc(2026, 12, 14, 7, 0)), 7);
        // Over 2026, key 146 counts 52 Sundays, less the one skipped in
        // March and plus the one doubled in October.
        let start = utc(2026, 1, 1, 0, 0);
        let end = utc(2027, 1, 1, 0, 0);
        let mut counts = [0_u32; 168];
        let mut t = start;
        while t < end {
            counts[hour_of_week(t) as usize] += 1;
            t += 3600;
        }
        assert_eq!(counts[146], counts[145]);
        assert_eq!(counts.iter().sum::<u32>(), 8760);
        let text = words(&serving());
        assert!(
            text.contains("let weekday = (day + 3).rem_euclid(7); // 1970-01-01 was a Thursday")
        );
        assert!(text.contains("let start = last_sunday(year, 3) * 86_400 + 3600;"));
    }
}
