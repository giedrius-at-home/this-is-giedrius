//! Lesson 7: load testing and capacity planning.
//!
//! Its figures: a 100-second test of a server that stalls once, measured
//! by a closed loop timed from the send, by the same loop corrected as
//! HdrHistogram corrects, and by an open loop timed from the schedule;
//! one replica of the help desk swept from a low rate to twice its
//! capacity, with its throughput, its p95 time to first token and what a
//! bounded queue refuses; two mixes of prompt and answer lengths and the
//! GPU time they cost under a stated model; and a plan of replicas for a
//! peak, its growth, a target utilisation and spares, checked against one
//! replica lost at the peak.
//!
//! Sources, all read on 10 December 2026: wrk2's README at commit 44a94c1
//! (24 September 2019, the latest; the project has no releases); Vegeta
//! v12.13.0, its README; k6 v2.4.0, the documentation for v2.4.x (the
//! pages on open and closed models, the executors, constant-arrival-rate
//! and ramping-arrival-rate); Locust 2.48.0, the page "Writing a
//! locustfile"; HdrHistogram 2.2.2 (Java), `AbstractHistogram.java`
//! (`recordValueWithExpectedInterval`, `copyCorrectedForCoordinatedOmission`);
//! vLLM v0.34.0, `vllm/benchmarks/serve.py` (the load flags, the arrival
//! times, the client queue time), `vllm/benchmarks/lib/endpoint_request_func.py`
//! (where a request's clock starts) and `vllm/benchmarks/datasets/datasets.py`
//! (the random lengths); NVIDIA AIPerf v0.14.0, the pages "GenAI-Perf vs
//! AIPerf CLI Feature Comparison Matrix" and "Request Rate with Max
//! Concurrency". Every rate, size and time of the help desk is the
//! example's choice; every number of a figure is its model's, from a seed.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![loadtest()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "load-omission" => Box::new(Omission::new(spec)),
        "load-curve" => Box::new(Curve::new(spec)),
        "load-mix" => Box::new(Mix::new(spec)),
        "load-plan" => Box::new(Plan::new(spec)),
        _ => return None,
    })
}

/// The core of `omission.rs`, built with rustc 1.99.1 `-O` and run on the
/// server; the listing leaves out the `use` lines, `main`, the correction,
/// the percentiles and the printing.
const PROGRAM: &str = r#"const SERVICE: Duration = Duration::from_millis(20); // every request
const STALL_AT: f64 = 3.0; // s after the start
const STALL: Duration = Duration::from_millis(1000); // once
const RATE: f64 = 25.0; // requests a second, the schedule of both generators
const RUN: f64 = 10.0; // s of schedule
const USERS: usize = 2; // the closed generator's workers

/// One request: when it should have gone, when it went, when its answer came (s).
#[derive(Clone, Copy)]
struct Rec {
    intended: f64,
    sent: f64,
    done: f64,
}

/// A server on 127.0.0.1: one worker serves the requests of every connection
/// in the order they arrived, SERVICE each; the first after STALL_AT waits
/// STALL more.
fn server(start: Instant) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel::<(String, TcpStream)>();
    thread::spawn(move || {
        let mut stalled = false;
        for (line, mut reply) in rx {
            if !stalled && start.elapsed().as_secs_f64() >= STALL_AT {
                thread::sleep(STALL);
                stalled = true;
            }
            thread::sleep(SERVICE);
            let _ = writeln!(reply, "{line}");
        }
    });
    thread::spawn(move || {
        for conn in listener.incoming() {
            let conn = conn.unwrap();
            conn.set_nodelay(true).unwrap();
            let tx = tx.clone();
            thread::spawn(move || {
                let reply = conn.try_clone().unwrap();
                for line in BufReader::new(conn).lines() {
                    let Ok(line) = line else { break };
                    if tx.send((line, reply.try_clone().unwrap())).is_err() {
                        break;
                    }
                }
            });
        }
    });
    port
}

fn connect(port: u16) -> TcpStream {
    let conn = TcpStream::connect(("127.0.0.1", port)).unwrap();
    conn.set_nodelay(true).unwrap();
    conn
}

/// Sleeps until `at` seconds after `start`, if that is still ahead.
fn until(start: Instant, at: f64) {
    let now = start.elapsed().as_secs_f64();
    if at > now {
        thread::sleep(Duration::from_secs_f64(at - now));
    }
}

/// Closed: USERS workers, each with its share of the schedule, each sending
/// its next request only when the answer to the last one has come.
fn closed(port: u16, start: Instant) -> Vec<Rec> {
    let workers: Vec<_> = (0..USERS)
        .map(|u| {
            thread::spawn(move || {
                let conn = connect(port);
                let mut answers = BufReader::new(conn.try_clone().unwrap()).lines();
                let mut out = Vec::new();
                let mut i = u;
                while (i as f64) / RATE < RUN {
                    let intended = i as f64 / RATE;
                    until(start, intended); // late already? then at once
                    let sent = start.elapsed().as_secs_f64();
                    writeln!(&conn, "{i}").unwrap();
                    answers.next().unwrap().unwrap();
                    let done = start.elapsed().as_secs_f64();
                    out.push(Rec { intended, sent, done });
                    i += USERS;
                }
                out
            })
        })
        .collect();
    workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
}

/// Open: one thread sends on the schedule whatever has come back; another
/// reads the answers as they come.
fn open(port: u16, start: Instant) -> Vec<Rec> {
    let conn = connect(port);
    let n = (RUN * RATE) as usize;
    let writer = conn.try_clone().unwrap();
    let sender = thread::spawn(move || {
        let mut sent = Vec::with_capacity(n);
        for i in 0..n {
            until(start, i as f64 / RATE);
            sent.push(start.elapsed().as_secs_f64());
            writeln!(&writer, "{i}").unwrap();
        }
        sent
    });
    let mut done = vec![0.0; n];
    for line in BufReader::new(conn).lines().take(n) {
        let i: usize = line.unwrap().parse().unwrap();
        done[i] = start.elapsed().as_secs_f64();
    }
    let sent = sender.join().unwrap();
    (0..n)
        .map(|i| Rec { intended: i as f64 / RATE, sent: sent[i], done: done[i] })
        .collect()
}"#;

/// What `omission.rs` printed.
const RUN: &str = "service 20 ms, one stall of 1000 ms at 3 s; schedule 25 a second for 10 s
latency in ms                      count     p50     p90     p99     max
closed, 2 users, from send           250      20      40      42    1020
closed, from schedule                250      20     525     981    1021
closed, corrected (80 ms)            272      20      41     940    1020
open, from schedule                  250      20     526     981    1021
sent while the server stalled: closed 2, open 25
latest send after its schedule: closed 941 ms, open 2.2 ms
whole run 10.0 s";

// The hand example: 100 requests a second for 100 s, 1 ms each, and one
// stall of 10 s at 50 s.
const HAND_RATE: f64 = 100.0;
const HAND_AT: f64 = 50.0;
const HAND_STALL: f64 = 10.0;
/// The closed-loop question: users, think time and latency (s).
const USERS: f64 = 20.0;
const THINK: f64 = 3.0;
const FAST: f64 = 2.0;
const SLOW: f64 = 8.0;
/// The hold question: requests beyond the p99, at the help desk's peak.
const HOLD_TAIL: f64 = 50.0;
const HOLD_RATE: f64 = 2.0;
/// The help desk's peak, its growth in a year, and the replicas question's
/// target utilisation.
const PEAK: f64 = 2.0;
const GROWTH: f64 = 0.20;
const Q_TARGET: f64 = 0.75;
/// The objective: 95% of questions get their first token within 3 s; a
/// refused question has missed it.
const OBJ_SHARE: f64 = 0.95;
const OBJ_TTFT: f64 = 3.0;
/// One replica's capacity at the objective, as the curve finds it.
const CAPACITY: f64 = 0.25;

/// Seconds a request would wait for its answer, in the stall model: one
/// server, 1 ms a request, in the order of arrival, no work from `at` for
/// `stall` seconds. Returns when a request that arrives at `arrive` is done.
fn served(arrive: f64, free: f64, at: f64, stall: f64) -> f64 {
    let mut start = arrive.max(free);
    if stall > 0.0 && start >= at && start < at + stall {
        start = at + stall;
    }
    start + 0.001
}

/// One run of the stall model, measured three ways.
#[derive(Clone, Debug)]
struct Measured {
    /// A closed loop of one connection, timed from the send.
    closed: Vec<f64>,
    /// The same latencies with HdrHistogram's correction.
    corrected: Vec<f64>,
    /// An open loop, timed from the schedule: the true latencies.
    open: Vec<f64>,
    /// The highest latency in each second of the run, for each of the three.
    bins: [[f64; 100]; 3],
}

/// The stall model: `rate` requests a second for 100 s, a stall of
/// `stall` seconds at `at`.
fn measure(rate: f64, at: f64, stall: f64) -> Measured {
    let n = (rate * 100.0).round() as usize;
    let interval = 1.0 / rate;
    let mut bins = [[0.0; 100]; 3];
    let mut put = |row: usize, t: f64, v: f64| {
        let b = (t.max(0.0) as usize).min(99);
        if v > bins[row][b] {
            bins[row][b] = v;
        }
    };
    let (mut open, mut closed, mut corrected) = (Vec::new(), Vec::new(), Vec::new());
    let mut free = 0.0;
    for i in 0..n {
        let t = i as f64 / rate;
        let done = served(t, free, at, stall);
        free = done;
        open.push(done - t);
        put(2, t, done - t);
    }
    let mut done = 0.0_f64;
    for i in 0..n {
        // One connection: the next request goes at its time, or when the
        // last answer came if that is later.
        let sent = (i as f64 / rate).max(done);
        done = served(sent, done, at, stall);
        let v = done - sent;
        closed.push(v);
        put(0, sent, v);
        corrected.push(v);
        put(1, sent, v);
        // HdrHistogram 2.2.2: value − interval, − 2 × interval, ... while
        // at least one interval.
        let mut k = 1.0;
        let mut missing = v - interval;
        while missing >= interval {
            corrected.push(missing);
            put(1, sent + k * interval, missing);
            missing -= interval;
            k += 1.0;
        }
    }
    for v in [&mut open, &mut closed, &mut corrected] {
        v.sort_by(f64::total_cmp);
    }
    Measured {
        closed,
        corrected,
        open,
        bins,
    }
}

/// Little's law for a closed test: users ÷ (latency + think time).
fn closed_rate(users: f64, latency: f64, think: f64) -> f64 {
    users / (latency + think)
}

/// Seconds a test must hold for `tail` requests beyond the `p` quantile at
/// `rate` a second.
fn hold_seconds(tail: f64, p: f64, rate: f64) -> f64 {
    tail / (1.0 - p) / rate
}

/// Replicas for `design` requests a second at `capacity` each and target
/// utilisation `target`, plus `spare`.
fn replicas(design: f64, capacity: f64, target: f64, spare: u32) -> u32 {
    (design / (capacity * target) - 1e-9).ceil().max(1.0) as u32 + spare
}

// The cost model of the mix: lesson 2's pass, t(b) = t0 + t1 × b with
// t0 = 20 ms and t1 = 5 ms. A decoding step of 16 answers takes 100 ms, so
// an output token costs 100 ÷ 16 = 6.25 ms of GPU; a prompt is one pass of
// t0 and 0.25 ms a prompt token, the model's choice.
const T0: f64 = 20.0;
const PER_PROMPT: f64 = 0.25;
const BATCH: f64 = 16.0;
const PER_OUTPUT: f64 = (T0 + 5.0 * BATCH) / BATCH;

/// GPU milliseconds of one request with `p` prompt and `n` output tokens.
fn gpu_ms(p: f64, n: f64) -> f64 {
    T0 + PER_PROMPT * p + PER_OUTPUT * n
}

/// The question's request: a help-desk prompt and answer.
const Q_PROMPT: f64 = 400.0;
const Q_ANSWER: f64 = 250.0;

#[allow(clippy::too_many_lines)]
fn loadtest() -> Lesson {
    let hand = measure(HAND_RATE, HAND_AT, HAND_STALL);
    let hand_closed = nearest(&hand.closed, 0.99);
    let hand_corr = nearest(&hand.corrected, 0.99);
    let hand_true = nearest(&hand.open, 0.99);
    let fast_rate = closed_rate(USERS, FAST, THINK);
    let slow_rate = closed_rate(USERS, SLOW, THINK);
    let hold = hold_seconds(HOLD_TAIL, 0.99, HOLD_RATE);
    let gpu_q = gpu_ms(Q_PROMPT, Q_ANSWER) / 1000.0;
    let design = PEAK * (1.0 + GROWTH);
    let q_replicas = replicas(design, CAPACITY, Q_TARGET, 1);
    let bounded = Curve::new(&fig("load-curve"));
    let unbounded = Curve::new(&fig("load-curve").set("queue", "unbounded"));
    let best = bounded.best().unwrap_or(0);
    let at = |c: &Curve, rate: f64| c.points[stop(rate / 0.05, 1, 20) as usize - 1];
    let knee_next = at(&bounded, CAPACITY + 0.05);
    let half = at(&bounded, 0.5);
    let open_long = at(&unbounded, 0.6);
    let mix_doc = Mix::new(&fig("load-mix").set("ap", 2).set("ao", 0));
    let mixes = mix_doc.sides();
    Lesson::new("serving", "loadtest", "Load testing and capacity planning", 30)
    .summary("Run a load test that does not lie: open or closed loop and what each hides, coordinated omission and its two repairs, the tools by name, token-length mixes, the shape of a test and how long to hold it, the knee of the throughput-latency curve, and a plan of replicas that survives a lost one at the peak.")
    .text(&format!(
        r#"
The lessons of this course gave the parts: percentiles and the queue's knee, batching, the key-value cache, quantisation, admission and autoscaling. This one puts a number on the whole: **how much load can this service take while it still meets its objective, and what happens beyond that?** A load test answers it, if it is built so that it cannot flatter the server, and a capacity plan turns the answer into replicas.

The help desk's objective, the example's choice for this lesson: **95% of questions get their first token within {OBJ_TTFT} s**, and a question the server refuses counts as one that missed. Its peak is {PEAK} questions a second, expected to grow by {}% in a year. The answer a load test must give is one replica's **capacity at the objective**: the highest rate at which a replica still meets it. That is not the rate at which it is busy all the time; you will see that for the help desk's replica it is half of that.

A load test has two parts: a **generator** that sends requests and times the answers, and the **system under test**. Most of what goes wrong is in the first.
"#,
        tidy(GROWTH * 100.0, 0),
    ))
    .text(
        r#"
**Closed and open loops.** A **closed-loop** generator runs n users. Each sends a request, waits for the answer, perhaps waits a **think time** Z, and sends the next. Little's law (*Latency, throughput and the percentiles that matter*) says what rate that makes: n users are each either waiting for an answer, R seconds, or thinking, Z, so

```
rate = n ÷ (R + Z)
```

The rate is not yours to set: it falls as the server slows. When the server takes longer, the users send less, the queue that would have formed does not, and the test is **kind to a slow server**. An **open-loop** generator sends at a schedule, whatever the answers do, as the help desk's residents do: none of them knows that the server is slow until they have asked. Only an open loop shows what a slow server does to the people who keep coming.

So a closed loop answers "what latency do n users see who politely wait for each other", and an open loop "what latency does a rate of arrivals see". A service on the Internet gets the second. A closed loop is right only where the clients really are a fixed set that waits, such as a batch job with a fixed pool of workers.
"#,
    )
    .about(
        "closedrate",
        &format!(
            "A closed test runs {} users with a think time of {} s. At low load the server answers in {} s. Under a heavier model the answers take {} s. What rate does the test now send, in requests a second?",
            tidy(USERS, 0),
            tidy(THINK, 0),
            tidy(FAST, 0),
            tidy(SLOW, 0),
        ),
        (slow_rate * 100.0).round() / 100.0,
        0.02,
        "a second",
        &format!(
            "rate = n ÷ (R + Z) = {} ÷ ({} + {}) = **{}** a second. At {} s it was {} ÷ {} = {} a second.
\nThe server slowed fourfold, and the test answered by sending {} less. A dashboard of this test shows a latency that grew and a load that fell, and cannot say which caused which. Residents would have kept arriving at {} a second, and the queue they built would be the story; the test shows a calm {} a second instead. The tempting answer, {} a second, forgets that a user who waits does not send.",
            tidy(USERS, 0),
            tidy(SLOW, 0),
            tidy(THINK, 0),
            tidy(slow_rate, 2),
            tidy(FAST, 0),
            tidy(USERS, 0),
            tidy(FAST + THINK, 0),
            tidy(fast_rate, 0),
            pct(1.0 - slow_rate / fast_rate),
            tidy(fast_rate, 0),
            tidy(slow_rate, 2),
            tidy(fast_rate, 0),
        ),
    )
    .hint("Each user is either waiting R or thinking Z, then sends once.")
    .text(&format!(
        r#"
**Coordinated omission.** Gil Tene named it: the generator and the system under test coordinate, without meaning to, so that the generator leaves out exactly the requests that would have looked bad. The README of his wrk2 puts it in terms of the tool it was forked from: wrk times each request from its send, and "Since each connection will only begin to send a request after receiving a response", a server that stalls stops the generator too, and the model "exhibits a strong Coordinated Omission effect, through which most of the high latency artifacts" are left out.

A worked case. A service answers in 1 ms. A test sends {} requests a second for 100 s, 10 000 in all, over one connection: the next request goes at its scheduled time, or when the last answer came if that is later. At {} s the server stalls for {} s.

- **What the test records.** The request sent at {}.00 s waits {}. The 999 requests scheduled during the stall are not sent while it waits; when the answer comes the test is behind and sends them back to back, and each takes 1 ms. So it records 9 999 requests at 1 ms and one at {}: its p99, the time at rank 9 900, is **{}**, and so is its p99.99. Only the maximum shows anything.
- **What residents would have seen.** They arrive on schedule regardless. The 1 000 who arrive during the stall wait until it ends and are then served in order, 1 ms each: the one at 50.00 s waits 10.001 s, each later one 9 ms less (10 ms later in, 1 ms later out). 1% of 10 000 is 100, so the p99 is the 101st slowest.
"#,
        tidy(HAND_RATE, 0),
        tidy(HAND_AT, 0),
        tidy(HAND_STALL, 0),
        tidy(HAND_AT, 0),
        secs(hand.closed[hand.closed.len() - 1]),
        secs(hand.closed[hand.closed.len() - 1]),
        secs(hand_closed),
    ))
    .about(
        "truep99",
        "What is the true p99 of the worked case, the latency residents arriving on schedule would have had, in seconds?",
        (hand_true * 100.0).round() / 100.0,
        0.05,
        "s",
        &format!(
            "The 101st slowest is the request that arrived 100 × 10 ms = 1 s into the stall: 10.001 − 100 × 0.009 = **{} s**. The test reported {}: it was wrong by a factor of about {}.
\nA rule to remember: when a stall of D seconds holds more than 1% of a run's arrivals, the true p99 is about D less 1% of the run's length, here 10 − 1 = 9 s, whatever the rate. A tenth of the run went to a stall and the closed test's p99 did not move. The tempting answer is 10 s, the stall itself; the p99 lies 100 requests in from the worst.",
            tidy(hand_true, 3),
            secs(hand_closed),
            grouped((hand_true / hand_closed).round() as u128),
        ),
    )
    .hint("Find the request at rank 9 900 of 10 000: the 101st slowest. How far into the stall did it arrive, and how long did it then wait?")
    .text(&format!(
        r#"
**Two repairs.**

1. **Send on schedule and time from the intended send.** A request's latency starts when it *should* have gone, not when the generator got round to sending it. wrk2 "measures response latency from the time the transmission *should* have occurred according to the" constant throughput of the run. An open loop that really sends on time gets this for free; a closed loop with a schedule gets it by keeping the schedule's times.
2. **Correct the histogram.** If the generator cannot be changed, HdrHistogram adds what was missed. Its `recordValueWithExpectedInterval(value, expectedIntervalBetweenValueSamples)` (2.2.2, `AbstractHistogram.java`) records the value and then, "To compensate for the loss of sampled values", a series of smaller ones:

```java
for (long missingValue = value - expectedIntervalBetweenValueSamples;
        missingValue >= expectedIntervalBetweenValueSamples;
        missingValue -= expectedIntervalBetweenValueSamples) {{
    recordSingleValue(missingValue);
}}
```

`copyCorrectedForCoordinatedOmission` does the same afterwards, to a histogram already recorded. In the worked case, with an interval of 10 ms, the 10.001 s value brings 999 more, 9.991 s down to 0.011 s: 10 999 values, whose p99 is **{}**, against the true {}. The correction knows the schedule but not the queue that forms after a stall, so it is an estimate; sending on schedule is the measurement.

The same trap is in a tool you have used. `vllm bench serve` (v0.34.0) starts a request's clock at `st = time.perf_counter()`, just before the HTTP request goes. With `--max-concurrency`, a request whose time has come first waits for a free place; the code keeps that wait apart, as `client_queue_time = start_time - request_arrival_time`, and it is printed only if you name `client_queue_time` in `--percentile-metrics`. Its TTFT is then the server's, not the resident's.
"#,
        secs(hand_corr),
        secs(hand_true),
    ))
    .figure(
        fig("load-omission").set("stall", 10),
        "The worked case as a model: one server, 1 ms a request, 100 s of schedule, one stall you place and size. Each row is a latency against the time a request was sent (closed loop) or should have been sent (the other two), the highest in each second, on a log scale from 0.5 ms to 20 s; bars over 1 s are drawn as bad. Top: one connection, timed from the send. Middle: the same with HdrHistogram's correction, the added values placed where their requests were due. Bottom: an open loop, timed from the schedule. Every number is the model's.",
    )
    .goal(
        "hidden",
        "Make a stall that the closed loop does not see at its p99 (still at most 2 ms) while the true p99 is over a second.",
        fig("load-omission"),
        "hidden=1",
        &format!(
            "A stall of 2 s or more, anywhere in the run, at either rate. With 2 s at 100 a second the closed loop's p99 is {} and the true p99 {}; with 1 s the true p99 is only {}, because the stall then holds 1% of the arrivals and the p99 lands at its edge.
\nThe closed loop records one slow request for any stall, however long, so its p99 never moves. Raise the stall to 20 s, a fifth of the run, and it still reports 1 ms. The corrected row follows the true one, a little under it.",
            secs(nearest(&measure(HAND_RATE, HAND_AT, 2.0).closed, 0.99)),
            secs(nearest(&measure(HAND_RATE, HAND_AT, 2.0).open, 0.99)),
            secs(nearest(&measure(HAND_RATE, HAND_AT, 1.0).open, 0.99)),
        ),
    )
    .hint("The true p99 passes 1 s only when the stall is longer than 1% of the run plus a second.")
    .text(&format!(
        r#"
**The same, on this machine.** A toy server and both generators, in std Rust, written for this lesson. The server listens on 127.0.0.1; one worker serves every request in the order of arrival with a 20 ms `thread::sleep`, and once, at the first request after 3 s, sleeps 1 s more. Two servers start together, one for each generator. The closed generator has 2 workers, each with half of a schedule of 25 requests a second, each sending its next request only when its last answer has come. The open one sends on the schedule from one thread and reads the answers on another:

```rust
{PROGRAM}
```

The listing leaves out the `use` lines, `main` (which starts two servers and runs both generators at once), the correction, the percentiles and the printing. Built with `rustc -O --edition 2024` (1.99.1) and run on the course's server, two shared cores, under `timeout 30`:

```
{RUN}
```

By construction: the 20 ms, the stall of 1 000 ms, the schedule, and the counts that follow from them. Measured, and about, on two shared cores: the milliseconds. The closed loop's p99 is 42 ms. Each of its 2 workers sent one request into the stall and then waited, so it sent 2 while the open loop sent all 25 on schedule; the closed loop recorded its two slow answers, and the catching up after them, two workers back to back on one server, at 40 ms. Timed from its schedule, the same closed loop shows the open loop's 981 ms: the latency was there, the clock was started in the wrong place. The open loop sent every request within 2.2 ms of its schedule, so it was not measuring itself. The corrected histogram added 22 values to the 250 and reads 940 ms. A second run printed the same to within 1 ms in every column. Mind the count: 250 requests leave only 2 beyond the p99, so its value is the third slowest; the lesson here is the gap, 42 ms against 981, not either number to the millisecond.
"#
    ))
    .text(
        r#"
**The tools, each from its own documentation.**

- **wrk2** (its README at commit 44a94c1, 2019; it has no releases): "wrk modifed to produce a constant throughput load, and accurate latency details to the high 9s". `-R` or `--rate` sets the throughput in total requests a second across all connections (default 1 000); `--latency` prints the percentiles, `--u_latency` the "uncorrected latency histogram" beside them, a direct view of the omission. It calibrates for 10 s, so a run should be longer. `wrk -t2 -c100 -d30s -R2000 --latency http://127.0.0.1:80/index.html`.
- **Vegeta** (v12.13.0), "built out of a need to drill HTTP services with a constant request rate": `-rate` (default `50/1s`), and its workers grow as needed (`-max-workers` is unbounded by default). "A `-rate` of `0` or `infinity` means vegeta will send requests as fast as possible", and with `-max-workers` that models "a fixed set of concurrent users sending requests serially": a closed loop. `echo "GET http://localhost/" | vegeta attack -duration=5s | tee results.bin | vegeta report` gives the 50th, 90th, 95th and 99th percentiles.
- **k6** (v2.4.0) names both models. Closed: "VU iterations start only when the last iteration finishes" (the executors `constant-vus` and `ramping-vus`); open: "VUs arrive independently of iteration completion" (`constant-arrival-rate`, `ramping-arrival-rate`), and its page says the closed model's problem is "known as *coordinated omission*". An arrival-rate executor starts iterations "as long as the test has enough allocated VUs": `preAllocatedVUs` and `maxVUs` must cover rate × latency; if they do not, k6 drops the iterations it has no VU for and counts them in `dropped_iterations`. They are never timed, so check that the counter is 0 before you trust the latencies.
- **Locust** (2.48.0) runs users, each executing tasks in a loop: "If no wait_time is specified, the next task will be executed as soon as one finishes". `constant_throughput(x)` makes a task run "(at most) X times per second", and "Wait time can only constrain the throughput, not launch new Users to reach the target": closed, however it is paced.

An open test in k6 for the help desk (NOT RUN: no load generator may be installed here):

```javascript
import http from 'k6/http';

export const options = {
  scenarios: {
    desk: {
      executor: 'constant-arrival-rate',
      rate: 2,
      timeUnit: '1s',
      duration: '10m',
      preAllocatedVUs: 50,
      maxVUs: 200,
    },
  },
};

export default function () {
  http.post('http://localhost:8000/v1/completions', JSON.stringify({
    model: 'HuggingFaceTB/SmolLM2-360M-Instruct',
    prompt: 'Wanneer is het gemeentehuis open?',
    max_tokens: 250,
  }), { headers: { 'Content-Type': 'application/json' } });
}
```
"#,
    )
    .multi(
        "openloop",
        "Which of these tests keep sending at their rate while the server stalls?",
        &[
            "wrk2 with -R 2000",
            "Vegeta attack with -rate=50/1s and its default workers",
            "k6 with the constant-vus executor",
            "k6 with constant-arrival-rate and enough VUs allocated",
            "Locust with wait_time = constant_throughput(1) for each user",
            "vllm bench serve with --request-rate 8 and --max-concurrency 4",
        ],
        &[0, 1, 3],
        "wrk2, Vegeta at a rate (its workers grow as needed) and k6's arrival-rate executors send on a schedule. k6's `constant-vus` is a closed loop by its own documentation. Locust's `constant_throughput` is a ceiling, not a schedule: a user still waits for its task, so a stall stops it. `vllm bench serve` with `--max-concurrency 4` holds the fifth request until one of the four comes back: during a stall it sends nothing, and the wait it then spends in the semaphore is left out of its TTFT unless you ask for `client_queue_time`.
\nThe test to apply to any tool: does a slow answer delay the next send? If yes, the loop is closed, whatever the documentation calls its pacing.",
    )
    .text(&format!(
        r#"
**For a language model the unit is the token.** A request's cost and its latency follow its prompt and answer lengths: the prompt's prefill sets the TTFT, the answer's length sets the number of decoding steps, and both fill the key-value cache. So a load test must fix the **distribution** of lengths, from logged traffic or a stated one, and report it. A test with short prompts and short answers flatters the server twice: cheap prefills, few steps.

Report TTFT, inter-token latency and end-to-end percentiles, and tokens a second in and out, against the rate or the concurrency. The tools:

- `vllm bench serve` (v0.34.0) is open with `--request-rate` (arrival gaps from a gamma distribution, rescaled so that the run lasts exactly the prompts ÷ the rate; the default `--burstiness` of 1 "follows Poisson process", `--burstiness inf` gives equal gaps, and `--request-rate inf`, the default, sends all at once), can ramp with `--ramp-up-strategy linear` or `exponential` between `--ramp-up-start-rps` and `--ramp-up-end-rps`, and sends `--num-warmups` requests first (default 0). Its `random` dataset draws lengths around `--random-input-len` (default 1024) and `--random-output-len` (default 128), within `--random-range-ratio` of them ("Values must be in [0, 1)"); `sharegpt`, `burstgpt` and `timed_trace` replay recorded traffic instead.
- **AIPerf** (v0.14.0), from NVIDIA: its documentation calls it "the successor to GenAI-Perf". `aiperf profile` takes `--concurrency` or `--request-rate` (with `--request-rate-mode poisson` or `constant`), or both, where the rate sets when requests try to start and "the semaphore controls **whether** they can proceed"; the lengths come from options such as `--synthetic-input-tokens-mean` and `--output-tokens-mean`.

The cost model of the next figure is lesson 2's pass, t(b) = t0 + t1 × b with t0 = 20 ms and t1 = 5 ms: a decoding step for 16 running answers takes 100 ms, so an answer token costs {} ms of GPU; a prompt costs one pass of t0 plus {} ms a token (the model's choice: prefill works on all of a prompt's tokens at once).
"#,
        tidy(PER_OUTPUT, 2),
        tidy(PER_PROMPT, 2),
    ))
    .figure(
        fig("load-mix"),
        "Two mixes of requests, A and B, each 1 000 requests drawn from a seed: prompt and answer lengths log-normal around the means you pick (short 100, help desk 400, documents 1 600 prompt tokens; short 60, help desk 250, long 600 answer tokens), each histogram on a log scale. GPU time a request is the model of the text, 20 ms + 0.25 ms a prompt token + 6.25 ms an answer token; at the help desk's 2 requests a second, GPU-seconds a second is the number of GPUs kept busy. The TTFT floor is the prefill alone, with no queue. A model, not a measurement.",
    )
    .goal(
        "twice",
        "Make two mixes that differ twofold in GPU time a request (a ratio between 1.9 and 2.1), at the same request rate.",
        fig("load-mix"),
        "twice=1",
        &format!(
            "For example A: documents with short answers, B: short prompts with help-desk answers: {} against {} GPU-seconds a request. Mix A carries {} prompt tokens on average, B {}, yet B costs twice as much: in this model an answer token costs 25 times a prompt token, because every answer token is a decoding step shared by 16 answers, while a prompt's tokens go through in one pass.
\nSo \"2 requests a second\" is no load at all until the lengths are fixed. Report requests a second and tokens a second, in and out, with the length distributions. And the other way: mix A's prompts make its TTFT floor the higher one, so a test with short prompts flatters the TTFT, and one with short answers flatters the GPU-hours.",
            tidy(mixes.0.gpu, 2),
            tidy(Mix::new(&fig("load-mix").set("ap", 0).set("ao", 1)).sides().0.gpu, 2),
            grouped(mixes.0.prompt.round() as u128),
            tidy(Mix::new(&fig("load-mix").set("ap", 0).set("ao", 1)).sides().0.prompt, 0),
        ),
    )
    .hint("Answer tokens cost far more than prompt tokens here. Change the answer lengths of one mix first.")
    .about(
        "gpusec",
        &format!(
            "Under the model, how many GPU-seconds does one help-desk request take, with {} prompt tokens and {} answer tokens?",
            tidy(Q_PROMPT, 0),
            tidy(Q_ANSWER, 0),
        ),
        (gpu_q * 100.0).round() / 100.0,
        0.01,
        "s",
        &format!(
            "20 ms + {} × 0.25 ms + {} × 6.25 ms = 0.02 + {} + {} s = {} s, so **{} s**. At 2 requests a second that is {} GPU-seconds a second: {} GPUs kept busy, before any headroom.
\nThe prompt's pass is {} of it. The tempting shortcut, counting all {} tokens alike, would make a document-heavy mix look expensive and a chatty one cheap, the wrong way round under this model.",
            tidy(Q_PROMPT, 0),
            tidy(Q_ANSWER, 0),
            tidy(PER_PROMPT * Q_PROMPT / 1000.0, 3),
            tidy(PER_OUTPUT * Q_ANSWER / 1000.0, 4),
            tidy(gpu_q, 4),
            tidy(gpu_q, 2),
            tidy(gpu_q * 2.0, 2),
            tidy(gpu_q * 2.0, 1),
            pct((T0 + PER_PROMPT * Q_PROMPT) / gpu_ms(Q_PROMPT, Q_ANSWER)),
            tidy(Q_PROMPT + Q_ANSWER, 0),
        ),
    )
    .text(
        r#"
**The shape of a test.**

1. **Warm-up.** The first requests pay for compiling, CUDA graphs, cold caches and connections. Send some and throw their numbers away (`--num-warmups` in `vllm bench serve`).
2. **Steps or a ramp.** Raise the rate in steps (1, 2, 4, 8 a second) or along a ramp, so that each rate gives one point of a curve.
3. **A hold** at each step, long enough for the percentile you report. *Latency, throughput and the percentiles that matter* gave the count: for k requests beyond the p-th percentile you need n ≥ k ÷ (1 − p) requests, and at a rate λ that takes n ÷ λ seconds.
4. **A soak**: hours at the expected peak, for what grows slowly: memory, the queue, files, fragmentation of the cache.
5. **A spike**: a sudden jump, for the queue and the autoscaler (*Autoscaling and cold starts*).

**The generator can be the bottleneck.** Its own CPU (a single-threaded tool at 100% of a core sends late), its connections (k6's VUs run out, a pool is too small) and its clock (a busy machine wakes a sleeping thread late). Check each: watch the generator's CPU; record how late each request left against its schedule, as the program above does (2.2 ms at worst for the open loop); and run the generator on another machine than the server, laptoptwo against laptopone over their cable. If the latency changes when you move the generator, it was measuring itself.

**The curve.** Each step gives the offered rate, the throughput (answers a second) and the latency percentiles. Below capacity throughput follows the offered rate and latency hardly moves; at the **knee** the latency rises steeply; beyond it throughput stops rising, and what grows instead depends on the queue (*Queues, admission and backpressure*): an unbounded queue grows for as long as you test, a bounded one refuses.
"#,
    )
    .figure(
        fig("load-curve"),
        &format!(
            "One replica of the help desk as a model, swept from 0.05 to 1 request a second: 6 answers at once, each taking 6 to 18 s (uniform, 12 on average), so it can finish 0.5 a second; a question's first token comes 0.3 s after it starts; Poisson arrivals, 20 000 requests a rate, from a seed. With the bounded queue, a question that finds 12 waiting is refused. Top: throughput against the offered rate, with the diagonal where they are equal. Bottom: the p95 time to first token on a log scale, a refused question counting as missed, against the objective of {OBJ_TTFT} s.",
        ),
    )
    .goal(
        "knee",
        "Find this replica's capacity at the objective: the highest rate at which 95% of questions still get their first token within 3 s.",
        fig("load-curve"),
        "best=1",
        &format!(
            "**{} a second.** There the p95 TTFT is {} s; one step on, at {}, it is {} s. The replica can finish 0.5 a second, yet at {} a second, busy {} of the time, more than one question in twenty already waits over 3 s for its first token: six slots of 12-second answers are few, and a burst of arrivals fills them.
\nAt 0.5 a second, its full capacity, throughput is {} and the bounded queue refuses {}. With an unbounded queue, at 0.6 the p95 is {} s, and it is that only because the test lasted {} hours: run it twice as long and it roughly doubles, because the queue grows by the excess of arrivals over answers every second. Beyond the knee the latency is a property of the test's length, not of the server, and a report that quotes it without the length says nothing.",
            tidy(f64::from(best) * 0.05, 2),
            tidy(at(&bounded, f64::from(best) * 0.05).p95, 1),
            tidy(f64::from(best + 1) * 0.05, 2),
            tidy(knee_next.p95, 1),
            tidy(CAPACITY + 0.05, 2),
            pct((CAPACITY + 0.05) * 12.0 / 6.0),
            tidy(half.throughput, 3),
            pct(half.refused),
            grouped(open_long.p95.round() as u128),
            tidy(open_long.length / 3600.0, 1),
        ),
    )
    .hint("Step the rate up until the p95 passes the dashed objective line; the answer is the step before.")
    .about(
        "hold",
        &format!(
            "You report the p99 of each step and want {} requests beyond it. At the help desk's {} questions a second, how many minutes must each step hold?",
            tidy(HOLD_TAIL, 0),
            tidy(HOLD_RATE, 0),
        ),
        (hold / 60.0 * 10.0).round() / 10.0,
        0.5,
        "minutes",
        &format!(
            "n = {} ÷ (1 − 0.99) = {} requests; at {} a second that is {} s, **{} minutes**, after the warm-up.
\nFive steps of that are three and a half hours of a GPU, which is why tests are often run at too few requests and reported at too high a percentile. Shorter honest options: report the p95 (a fifth of the time for the same {} beyond it), or keep k at 10 and accept a p99 uncertain by a third.",
            tidy(HOLD_TAIL, 0),
            grouped((HOLD_TAIL / 0.01).round() as u128),
            tidy(HOLD_RATE, 0),
            grouped(hold.round() as u128),
            tidy(hold / 60.0, 1),
            tidy(HOLD_TAIL, 0),
        ),
    )
    .task(
        r#"
Load-test the model server of the first lesson, the way the lab will, on laptopone (RTX 3050 Ti, 4 GB) with the vLLM v0.34.0 virtual environment of the first lesson. In one terminal:

```bash
source .venv/bin/activate
vllm serve HuggingFaceTB/SmolLM2-360M-Instruct
```

In a second terminal, a step of the curve for each rate:

```bash
source .venv/bin/activate
for rate in 1 2 4 8 16; do
  vllm bench serve --model HuggingFaceTB/SmolLM2-360M-Instruct \
    --dataset-name random --random-input-len 400 --random-output-len 250 \
    --random-range-ratio 0.5 --ignore-eos --seed 1 \
    --num-warmups 20 --num-prompts 600 --request-rate $rate \
    --percentile-metrics ttft,itl,e2el --metric-percentiles 50,95,99 \
    --save-result
done
```

Then repeat the rate of 8 with `--max-concurrency 4` and `--percentile-metrics ttft,itl,e2el,client_queue_time`. Write down for each run the request throughput, output tokens a second and the p95 TTFT; find the knee and this laptop's capacity at a p95 TTFT of 3 s; and compare the closed run's TTFT with its TTFT plus its client queue time. Watch `top` meanwhile: the generator shares laptopone's CPU with the server, and if its Python process sits at 100% of a core, the highest rates measured the generator.
"#,
    )
    .text(&format!(
        r#"
**From the curve to a plan.** One replica's capacity at the objective, μ, comes from the curve: {CAPACITY} a second for the help desk's. Then:

- the **peak** to plan for: today's peak with its growth over the plan's horizon, {PEAK} × {} = {} a second;
- a **target utilisation** u under 1 for what the curve did not test: the growth during a cold start (*Autoscaling and cold starts*: u ≤ λ ÷ (λ + g × T)), a peak sharper than the hourly mean;
- **spares**: a replica can fail at the peak, and its replacement starts cold. With N + 1 the plan meets the objective with one replica lost.

```
replicas = ⌈peak ÷ (μ × u)⌉ + spare
```

The curve fed one replica on its own, as a balancer that spreads questions at random feeds each replica of a fleet, so μ × N is the fleet's capacity only under that routing. *Autoscaling and cold starts* sized 6 replicas on the full 0.5 a second, and its model met its objective: there the whole fleet sat behind one queue, where 36 slots share every burst, and a question was late only after waiting 5 s. A shared queue or a least-loaded balancer raises a replica's capacity at the objective; measure the fleet behind its real balancer before you trust either number.

**Testing in production** completes a test lab can only approximate. **Shadow traffic** copies real requests to a new version and throws its answers away, so it meets real lengths and real arrivals with no resident affected. A **canary** sends a small share of real users to the new version and compares its TTFT and error rate with the old one's before sending more.

**Reporting honestly.** *Strong and weak scaling, measured honestly* gave the checklist: everything needed to repeat it, and the date. For a load test that is: the hardware (GPU, its memory, the host), the model and its precision, the engine, its version and its flags, the length distributions of prompts and answers, open or closed loop and the rate or the users, the warm-up and the hold of each step, the percentiles and how many requests each rests on, where the generator ran, and the date.
"#,
        tidy(1.0 + GROWTH, 1),
        tidy(design, 1),
    ))
    .number(
        "replicas",
        &format!(
            "The help desk plans for {} a second ({} today, {}% growth), a replica's capacity at the objective is {} a second, the target utilisation is {}, and one spare covers a lost replica. How many replicas?",
            tidy(design, 1),
            tidy(PEAK, 0),
            tidy(GROWTH * 100.0, 0),
            tidy(CAPACITY, 2),
            tidy(Q_TARGET, 2),
        ),
        f64::from(q_replicas),
        "replicas",
        &format!(
            "{} ÷ ({} × {}) = {} ÷ {} = {}, rounded up to {}, plus 1: **{}**.
\nThe tempting {} plans on the replica's full capacity of 0.5 a second ({} ÷ (0.5 × {}) = {}, rounded up, plus one): the rate at which it is always busy. With each replica fed on its own, the 7 left at the grown peak would carry 0.34 a second each, past the curve's knee, where the p95 TTFT is well over the objective's 3 s. The curve's capacity at the objective halves it, and that doubles the plan. At {} GPU-hours a day this is the expensive line of the budget, which is why it is worth measuring honestly.",
            tidy(design, 1),
            tidy(CAPACITY, 2),
            tidy(Q_TARGET, 2),
            tidy(design, 1),
            tidy(CAPACITY * Q_TARGET, 4),
            tidy(design / (CAPACITY * Q_TARGET), 2),
            q_replicas - 1,
            q_replicas,
            replicas(design, 0.5, Q_TARGET, 1),
            tidy(design, 1),
            tidy(Q_TARGET, 2),
            tidy(design / (0.5 * Q_TARGET), 1),
            q_replicas * 24,
        ),
    )
    .hint("Divide the planned peak by μ × u, round up, then add the spare.")
    .figure(
        fig("load-plan"),
        &format!(
            "A plan for the help desk: the peak you set grown by the growth you set, a replica's capacity at the objective of {CAPACITY} a second (the curve's), your target utilisation and spares. Each box is a replica; the last is lost at the peak, and the others' fill is the share of their capacity at the objective that the grown peak then takes. GPU-hours count a fixed fleet all day.",
        ),
    )
    .goal(
        "plan",
        "For today's peak of 2 a second and 20% growth, find the cheapest plan that still meets the objective at the grown peak with one replica lost.",
        fig("load-plan"),
        "peak=2&growth=20&survive=1&cheapest=1",
        &format!(
            "{} replicas: 2.4 ÷ 0.25 = 9.6, so 10 carry the grown peak and an eleventh covers the lost one. With one spare and a target of 1, or no spare and a target of 0.95 (2.4 ÷ 0.2375 = 10.1, rounded up to 11): either way, 11. With 10, one lost leaves 9 × 0.25 = 2.25 a second against 2.4.
\nOn a normal day at today's peak the 11 run at {} of their capacity at the objective: the spare and the growth are paid for every day. A target of 0.75 for the cold start on top would make it {}, and so the plan is where the autoscaler of the last lesson earns its keep: it keeps the spares for the hours that need them.",
            replicas(design, CAPACITY, 1.0, 1),
            pct(PEAK / (f64::from(replicas(design, CAPACITY, 1.0, 1)) * CAPACITY)),
            replicas(design, CAPACITY, 0.75, 1),
        ),
    )
    .hint("A plan survives when the replicas less one carry the grown peak at μ each. Then trim the target or the spare until one fewer would not.")
    .text(
        r#"
**What you can do now**

- Say what a load test must answer, the highest rate that meets the objective and what happens beyond it, and tell an open loop from a closed one in any tool by asking whether a slow answer delays the next send.
- Compute the rate of a closed test, n ÷ (R + Z), and the true p99 of a stall that a closed test hides; repair it by sending on schedule and timing from the intended send, or by HdrHistogram's correction.
- Fix the prompt and answer length distributions, report TTFT, ITL, end-to-end and tokens a second against rate, and price a request in GPU-seconds under a stated model.
- Shape a test: warm-up, steps, a hold long enough for the percentile, a soak and a spike; and catch the generator measuring itself.
- Read the knee of a throughput-latency curve, take a replica's capacity at the objective from it, and plan replicas = ⌈peak ÷ (μ × u)⌉ + spare that survive one lost at the peak.

Next: the lab, Serve, batch, overload, measure.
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

    /// A standard normal draw (Box-Muller).
    fn normal(&mut self) -> f64 {
        let (u1, u2) = (self.next(), self.next());
        (-2.0 * (1.0 - u1).ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }
}

/// The value at rank ⌈q·n⌉ of `sorted` (the nearest-rank percentile).
fn nearest(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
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

/// A share as a percentage to three significant digits: "12.5%".
fn pct(share: f64) -> String {
    let v = share * 100.0;
    if v == 0.0 {
        return "0%".to_owned();
    }
    let places = (2.0 - v.abs().log10().floor()).clamp(0.0, 6.0) as usize;
    format!("{}%", tidy(v * (1.0 + 1e-12), places))
}

/// A latency in seconds as it is read: "1 ms", "101 ms", "9.1 s".
fn secs(value: f64) -> String {
    if value >= 1.0 {
        format!("{} s", tidy(value, if value >= 100.0 { 0 } else { 1 }))
    } else {
        format!("{} ms", tidy(value * 1000.0, 0))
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

const X0: f64 = 44.0;
const X1: f64 = 388.0;

// load-omission

/// The stall model, measured three ways, with the stall placed and sized.
struct Omission {
    fast: bool,
    at: f64,
    stall: f64,
    m: Measured,
}

impl Omission {
    const ROWS: [&'static str; 3] = [
        "closed loop, timed from the send",
        "closed loop, corrected",
        "open loop, timed from the schedule",
    ];

    fn new(spec: &FigureSpec) -> Self {
        let fast = spec.whole("rate", 100) != 10;
        let at = f64::from(stop(spec.number("at", HAND_AT) / 5.0, 0, 16)) * 5.0;
        let stall = f64::from(stop(spec.number("stall", 0.0) * 2.0, 0, 40)) / 2.0;
        let rate = if fast { 100.0 } else { 10.0 };
        Self {
            fast,
            at,
            stall,
            m: measure(rate, at, stall),
        }
    }

    fn rate(&self) -> f64 {
        if self.fast { 100.0 } else { 10.0 }
    }

    fn run(&mut self) {
        self.m = measure(self.rate(), self.at, self.stall);
    }

    fn p99s(&self) -> [f64; 3] {
        [
            nearest(&self.m.closed, 0.99),
            nearest(&self.m.corrected, 0.99),
            nearest(&self.m.open, 0.99),
        ]
    }

    fn y(v: f64, bottom: f64) -> f64 {
        let (lo, hi) = (0.0005_f64.log10(), 20.0_f64.log10());
        let d = (v.clamp(0.0005, 20.0).log10() - lo) / (hi - lo);
        (bottom - 52.0 * d).round()
    }

    fn x(t: f64) -> f64 {
        X0 + (X1 - X0) * t / 100.0
    }
}

impl Figure for Omission {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p99 = self.p99s();
        svg.text(
            (X0, 14.0),
            "lf-small lf-muted",
            &format!(
                "{} requests a second for 100 s, 1 ms each",
                tidy(self.rate(), 0)
            ),
        );
        if self.stall > 0.0 {
            let (a, b) = (Self::x(self.at), Self::x((self.at + self.stall).min(100.0)));
            svg.rect((a, 24.0, (b - a).max(2.0), 262.0), 0.0, "lf-soft");
            svg.text(
                (a.min(330.0), 34.0),
                "lf-small lf-bold",
                &format!("stall {}", secs(self.stall)),
            );
        }
        for (row, name) in Self::ROWS.iter().enumerate() {
            let top = 40.0 + 84.0 * row as f64;
            let bottom = top + 72.0;
            svg.text((X0, top + 10.0), "lf-small", name);
            svg.text(
                (X1, top + 10.0),
                "lf-small lf-end lf-bold",
                &format!("p99 {}", secs(p99[row])),
            );
            svg.line((X0, bottom), (X1, bottom), "lf-rule");
            let one = Self::y(1.0, bottom);
            svg.line((X0, one), (X1, one), "lf-rule lf-dash");
            svg.text((X0 - 4.0, one + 4.0), "lf-small lf-end lf-muted", "1 s");
            svg.text(
                (X0 - 4.0, Self::y(0.001, bottom) + 4.0),
                "lf-small lf-end lf-muted",
                "1 ms",
            );
            let (mut low, mut high) = (String::new(), String::new());
            for (b, &v) in self.m.bins[row].iter().enumerate() {
                if v <= 0.0 {
                    continue;
                }
                let x = Self::x(b as f64 + 0.5);
                let seg = format!("M{x} {bottom} V{} ", Self::y(v, bottom));
                if v > 1.0 { &mut high } else { &mut low }.push_str(&seg);
            }
            if !low.is_empty() {
                svg.path(low.trim_end(), "lf-none lf-line");
            }
            if !high.is_empty() {
                svg.path(high.trim_end(), "lf-none lf-bad-line");
            }
        }
        let axis = 300.0;
        svg.line((X0, axis), (X1, axis), "lf-line");
        for t in [0.0, 25.0, 50.0, 75.0, 100.0] {
            let x = Self::x(t);
            svg.line((x, axis), (x, axis + 4.0), "lf-line");
            // The last label ends at its tick, inside the figure.
            let (lx, class) = if t == 100.0 {
                (x + 2.0, "lf-small lf-end")
            } else {
                (x, "lf-small lf-mid")
            };
            svg.text((lx, axis + 16.0), class, &format!("{} s", tidy(t, 0)));
        }
        svg.text(
            ((X0 + X1) / 2.0, axis + 29.0),
            "lf-small lf-mid lf-muted",
            "time the request was sent or due",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "rate",
                "Schedule",
                &["10 a second", "100 a second"],
                usize::from(self.fast),
            ),
            slider(
                "stall",
                "Stall",
                (0.0, 20.0, 0.5),
                self.stall,
                secs(self.stall),
            ),
            slider(
                "at",
                "Stall starts at",
                (0.0, 80.0, 5.0),
                self.at,
                format!("{} s", tidy(self.at, 0)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("rate") {
            self.fast = o == 1;
        } else if let Some(v) = action.set("stall") {
            self.stall = f64::from(stop(v * 2.0, 0, 40)) / 2.0;
        } else if let Some(v) = action.set("at") {
            self.at = f64::from(stop(v / 5.0, 0, 16)) * 5.0;
        } else {
            return;
        }
        self.run();
    }

    fn readout(&self) -> String {
        let p = self.p99s();
        let head = if self.stall > 0.0 {
            format!(
                "With a stall of {} at {} s and {} requests a second,",
                secs(self.stall),
                tidy(self.at, 0),
                tidy(self.rate(), 0)
            )
        } else {
            format!(
                "With no stall and {} requests a second,",
                tidy(self.rate(), 0)
            )
        };
        format!(
            "{head} the closed loop records a p99 of {} over {} requests, the corrected histogram {} over {} values, and the open loop, the truth, {}.",
            secs(p[0]),
            grouped(self.m.closed.len() as u128),
            secs(p[1]),
            grouped(self.m.corrected.len() as u128),
            secs(p[2]),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let p = self.p99s();
        all_wanted(goal, |key, value| match key {
            "hidden" => flag(value, p[0] <= 0.002 && p[2] >= 1.0),
            "stall" => is(value, self.stall),
            "rate" => is(value, self.rate()),
            _ => false,
        })
    }
}

// load-curve

/// One rate of the sweep.
#[derive(Clone, Copy, Debug)]
struct Point {
    throughput: f64,
    /// p95 time to first token, s; infinite when more than 5% were refused.
    p95: f64,
    refused: f64,
    /// Seconds of arrivals the point ran for.
    length: f64,
}

/// One replica: 6 slots, answers of 6 to 18 s, first token 0.3 s after a
/// start; Poisson arrivals at `rate`; a queue of 12 that refuses more when
/// `bounded`. 20 000 arrivals from seed 7.
fn sweep_point(rate: f64, bounded: bool) -> Point {
    const N: usize = 20_000;
    let mut rng = Rng(7);
    let mut slots = [0.0_f64; 6];
    let mut waiting: std::collections::VecDeque<f64> = std::collections::VecDeque::new();
    let mut t = 0.0;
    let mut ttft = Vec::with_capacity(N);
    let mut finish = Vec::with_capacity(N);
    let mut refused = 0usize;
    for _ in 0..N {
        t += rng.exp(1.0 / rate);
        let service = 6.0 + 12.0 * rng.next();
        while waiting.front().is_some_and(|s| *s <= t) {
            waiting.pop_front();
        }
        if bounded && waiting.len() >= 12 {
            refused += 1;
            ttft.push(f64::INFINITY);
            continue;
        }
        let mut k = 0;
        for j in 1..slots.len() {
            if slots[j] < slots[k] {
                k = j;
            }
        }
        let start = t.max(slots[k]);
        slots[k] = start + service;
        waiting.push_back(start);
        ttft.push(start - t + 0.3);
        finish.push(start + service);
    }
    ttft.sort_by(f64::total_cmp);
    let done = finish.iter().filter(|f| **f <= t).count();
    Point {
        throughput: done as f64 / t,
        p95: nearest(&ttft, OBJ_SHARE),
        refused: refused as f64 / N as f64,
        length: t,
    }
}

/// A replica swept over 20 rates, with the rate the reader looks at.
struct Curve {
    bounded: bool,
    /// The rate, in steps of 0.05 a second (1 to 20).
    step: u32,
    points: Vec<Point>,
}

impl Curve {
    fn new(spec: &FigureSpec) -> Self {
        let bounded = spec.text("queue", "bounded") != "unbounded";
        let step = stop(spec.number("rate", 0.1) / 0.05, 1, 20);
        Self {
            bounded,
            step,
            points: Self::sweep(bounded),
        }
    }

    fn sweep(bounded: bool) -> Vec<Point> {
        (1..=20)
            .map(|i| sweep_point(f64::from(i) * 0.05, bounded))
            .collect()
    }

    fn meets(p: &Point) -> bool {
        p.p95 <= OBJ_TTFT
    }

    /// The highest step that meets the objective.
    fn best(&self) -> Option<u32> {
        (1..=20u32)
            .rev()
            .find(|i| Self::meets(&self.points[*i as usize - 1]))
    }

    fn rate(&self) -> f64 {
        f64::from(self.step) * 0.05
    }

    fn point(&self) -> Point {
        self.points[self.step as usize - 1]
    }

    fn x(rate: f64) -> f64 {
        X0 + (X1 - X0) * rate
    }

    fn y_thr(v: f64) -> f64 {
        (138.0 - 100.0 * v / 0.6).round()
    }

    fn y_ttft(v: f64) -> f64 {
        let d = (v.clamp(0.1, 1000.0).log10() + 1.0) / 4.0;
        (280.0 - 100.0 * d).round()
    }
}

impl Figure for Curve {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (X0, 16.0),
            "lf-small lf-bold",
            "throughput, answers a second",
        );
        svg.line((X0, 138.0), (X1, 138.0), "lf-rule");
        svg.line((X0, 38.0), (X0, 138.0), "lf-rule");
        for v in [0.0, 0.25, 0.5] {
            svg.text(
                (X0 - 4.0, Self::y_thr(v) + 4.0),
                "lf-small lf-end lf-muted",
                &tidy(v, 2),
            );
        }
        svg.line(
            (Self::x(0.0), Self::y_thr(0.0)),
            (Self::x(0.6), Self::y_thr(0.6)),
            "lf-rule lf-dash",
        );
        svg.text(
            (Self::x(0.6) + 6.0, Self::y_thr(0.6) + 10.0),
            "lf-small lf-muted",
            "offered",
        );
        let path = |ys: &dyn Fn(&Point) -> f64| {
            self.points
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let x = Self::x((i + 1) as f64 * 0.05);
                    format!("{}{x} {}", if i == 0 { "M" } else { " L" }, ys(p))
                })
                .collect::<String>()
        };
        svg.path(
            &path(&|p| Self::y_thr(p.throughput)),
            "lf-none lf-accent-line",
        );
        svg.text((X0, 166.0), "lf-small lf-bold", "p95 time to first token");
        svg.line((X0, 280.0), (X1, 280.0), "lf-rule");
        svg.line((X0, 180.0), (X0, 280.0), "lf-rule");
        for (v, label) in [(0.1, "0.1 s"), (10.0, "10 s"), (1000.0, "1000 s")] {
            svg.text(
                (X0 - 4.0, Self::y_ttft(v) + 4.0),
                "lf-small lf-end lf-muted",
                label,
            );
        }
        let obj = Self::y_ttft(OBJ_TTFT);
        svg.line((X0, obj), (X1, obj), "lf-bad-line lf-dash");
        svg.text(
            (X1, obj - 4.0),
            "lf-small lf-end lf-bad",
            &format!("objective {OBJ_TTFT} s"),
        );
        svg.path(&path(&|p| Self::y_ttft(p.p95)), "lf-none lf-line");
        for (i, p) in self.points.iter().enumerate() {
            if p.p95.is_infinite() {
                let x = Self::x((i + 1) as f64 * 0.05);
                svg.circle((x, Self::y_ttft(1000.0)), 2.5, "lf-fill-bad");
            }
        }
        let x = Self::x(self.rate());
        svg.line((x, 30.0), (x, 284.0), "lf-accent-line");
        let p = self.point();
        svg.circle((x, Self::y_thr(p.throughput)), 4.0, "lf-on");
        svg.circle((x, Self::y_ttft(p.p95)), 4.0, "lf-on");
        svg.line((X0, 296.0), (X1, 296.0), "lf-line");
        for r in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let xr = Self::x(r);
            svg.line((xr, 296.0), (xr, 300.0), "lf-line");
            svg.text((xr, 312.0), "lf-small lf-mid", &tidy(r, 2));
        }
        svg.text(
            ((X0 + X1) / 2.0, 326.0),
            "lf-small lf-mid lf-muted",
            "offered rate, requests a second",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rate",
                "Offered rate",
                (0.05, 1.0, 0.05),
                self.rate(),
                format!("{} a second", tidy(self.rate(), 2)),
            ),
            pick(
                "queue",
                "Queue",
                &["refuses beyond 12", "unbounded"],
                usize::from(!self.bounded),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("rate") {
            self.step = stop(v / 0.05, 1, 20);
        } else if let Some(o) = action.picked("queue") {
            let bounded = o == 0;
            if bounded != self.bounded {
                self.bounded = bounded;
                self.points = Self::sweep(bounded);
            }
        }
    }

    fn readout(&self) -> String {
        let p = self.point();
        let ttft = if p.p95.is_infinite() {
            "more than 5% of questions are refused, so the p95 is missed".to_owned()
        } else {
            format!("the p95 time to first token is {} s", tidy(p.p95, 1))
        };
        format!(
            "At {} a second offered, the replica finishes {} a second, {ttft}, {} are refused, and the objective of {OBJ_TTFT} s is {}.",
            tidy(self.rate(), 2),
            tidy(p.throughput, 3),
            pct(p.refused),
            if Self::meets(&p) { "met" } else { "missed" },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "best" => flag(value, self.best() == Some(self.step)),
            "rate" => is(value, self.rate()),
            "queue" => value == if self.bounded { "bounded" } else { "unbounded" },
            _ => false,
        })
    }
}

// load-mix

const PROMPT_MIX: [(&str, f64); 3] = [
    ("short", 100.0),
    ("help desk", 400.0),
    ("documents", 1600.0),
];
const ANSWER_MIX: [(&str, f64); 3] = [("short", 60.0), ("help desk", 250.0), ("long", 600.0)];
/// The spread of the log-normal lengths.
const SIGMA: f64 = 0.6;
/// Requests a second, the help desk's peak.
const MIX_RATE: f64 = 2.0;

/// 1 000 lengths, log-normal around `mean`, whole tokens from 1 to 8 192.
fn lengths(mean: f64, seed: u64) -> Vec<f64> {
    let mut rng = Rng(seed);
    (0..1000)
        .map(|_| {
            let z = rng.normal();
            (mean * (SIGMA * z - SIGMA * SIGMA / 2.0).exp())
                .round()
                .clamp(1.0, 8192.0)
        })
        .collect()
}

/// What one mix costs.
#[derive(Clone, Debug)]
struct Side {
    prompts: Vec<f64>,
    answers: Vec<f64>,
    prompt: f64,
    answer: f64,
    /// GPU-seconds a request, mean.
    gpu: f64,
    /// p99 of the prefill alone, s.
    floor: f64,
}

fn side(p: usize, a: usize) -> Side {
    let prompts = lengths(PROMPT_MIX[p].1, 11 + p as u64);
    let answers = lengths(ANSWER_MIX[a].1, 21 + a as u64);
    let n = prompts.len() as f64;
    let gpu = prompts
        .iter()
        .zip(&answers)
        .map(|(p, a)| gpu_ms(*p, *a))
        .sum::<f64>()
        / n
        / 1000.0;
    let mut pre: Vec<f64> = prompts
        .iter()
        .map(|p| (T0 + PER_PROMPT * p) / 1000.0)
        .collect();
    pre.sort_by(f64::total_cmp);
    Side {
        prompt: prompts.iter().sum::<f64>() / n,
        answer: answers.iter().sum::<f64>() / n,
        gpu,
        floor: nearest(&pre, 0.99),
        prompts,
        answers,
    }
}

/// Two mixes of lengths at the same rate.
struct Mix {
    pick: [usize; 4],
    a: Side,
    b: Side,
}

impl Mix {
    const IDS: [&'static str; 4] = ["ap", "ao", "bp", "bo"];

    fn new(spec: &FigureSpec) -> Self {
        let get = |k: &str| spec.whole(k, 1).clamp(0, 2) as usize;
        let pick = [get("ap"), get("ao"), get("bp"), get("bo")];
        Self {
            pick,
            a: side(pick[0], pick[1]),
            b: side(pick[2], pick[3]),
        }
    }

    fn sides(&self) -> (&Side, &Side) {
        (&self.a, &self.b)
    }

    fn ratio(&self) -> f64 {
        self.a.gpu.max(self.b.gpu) / self.a.gpu.min(self.b.gpu)
    }

    fn hist(svg: &mut Svg, x0: f64, top: f64, values: &[f64], label: &str) {
        const BINS: usize = 24;
        let mut counts = [0usize; BINS];
        for v in values {
            let d = (v.max(10.0).log10() - 1.0) / 3.0;
            counts[((d * BINS as f64) as usize).min(BINS - 1)] += 1;
        }
        let most = counts.iter().copied().max().unwrap_or(1).max(1) as f64;
        svg.text((x0, top), "lf-small", label);
        let base = top + 44.0;
        let w = 180.0 / BINS as f64;
        for (i, c) in counts.iter().enumerate() {
            if *c == 0 {
                continue;
            }
            let h = (36.0 * (*c as f64 / most).sqrt()).max(1.0);
            svg.rect((x0 + w * i as f64, base - h, w - 1.0, h), 0.0, "lf-c2");
        }
        svg.line((x0, base), (x0 + 180.0, base), "lf-rule");
        svg.text((x0, base + 12.0), "lf-small lf-muted", "10");
        svg.text((x0 + 90.0, base + 12.0), "lf-small lf-mid lf-muted", "316");
        svg.text(
            (x0 + 180.0, base + 12.0),
            "lf-small lf-end lf-muted",
            "10 000",
        );
    }
}

impl Figure for Mix {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for (i, (name, s)) in [("Mix A", &self.a), ("Mix B", &self.b)].iter().enumerate() {
            let x0 = 8.0 + 204.0 * i as f64;
            svg.text((x0, 14.0), "lf-bold", name);
            Self::hist(&mut svg, x0, 32.0, &s.prompts, "prompt tokens");
            Self::hist(&mut svg, x0, 100.0, &s.answers, "answer tokens");
            let lines = [
                format!(
                    "mean {} in, {} out",
                    grouped(s.prompt.round() as u128),
                    grouped(s.answer.round() as u128)
                ),
                format!("GPU {} s a request", tidy(s.gpu, 2)),
                format!("{} GPUs busy at 2 a second", tidy(s.gpu * MIX_RATE, 2)),
                format!("TTFT floor, p99 {} s", tidy(s.floor, 2)),
            ];
            for (j, line) in lines.iter().enumerate() {
                svg.text((x0, 178.0 + 16.0 * j as f64), "lf-small", line);
            }
        }
        let top = self.a.gpu.max(self.b.gpu);
        for (i, (name, s)) in [("A", &self.a), ("B", &self.b)].iter().enumerate() {
            let y = 250.0 + 24.0 * i as f64;
            svg.text((24.0, y + 13.0), "lf-small lf-end lf-bold", name);
            let w = 300.0 * s.gpu / top;
            svg.rect(
                (32.0, y, w, 16.0),
                2.0,
                if i == 0 { "lf-c1" } else { "lf-c3" },
            );
            svg.text(
                (32.0 + w + 6.0, y + 12.0),
                "lf-small",
                &format!("{} s", tidy(s.gpu, 2)),
            );
        }
        svg.text(
            (200.0, 318.0),
            "lf-small lf-mid",
            &format!(
                "GPU time a request: the larger is {} times the smaller",
                tidy(self.ratio(), 2)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let prompts: Vec<&str> = PROMPT_MIX.iter().map(|m| m.0).collect();
        let answers: Vec<&str> = ANSWER_MIX.iter().map(|m| m.0).collect();
        vec![
            pick("ap", "A prompts", &prompts, self.pick[0]),
            pick("ao", "A answers", &answers, self.pick[1]),
            pick("bp", "B prompts", &prompts, self.pick[2]),
            pick("bo", "B answers", &answers, self.pick[3]),
        ]
    }

    fn act(&mut self, action: &Action) {
        for (i, id) in Self::IDS.iter().enumerate() {
            if let Some(o) = action.picked(id) {
                self.pick[i] = o.min(2);
                self.a = side(self.pick[0], self.pick[1]);
                self.b = side(self.pick[2], self.pick[3]);
            }
        }
    }

    fn readout(&self) -> String {
        format!(
            "Mix A ({} prompts, {} answers) takes {} GPU-seconds a request and mix B ({} prompts, {} answers) {}, so at the same 2 requests a second the larger needs {} times the GPU time of the smaller.",
            PROMPT_MIX[self.pick[0]].0,
            ANSWER_MIX[self.pick[1]].0,
            tidy(self.a.gpu, 2),
            PROMPT_MIX[self.pick[2]].0,
            ANSWER_MIX[self.pick[3]].0,
            tidy(self.b.gpu, 2),
            tidy(self.ratio(), 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let r = self.ratio();
        all_wanted(goal, |key, value| match key {
            "twice" => flag(value, (1.9..=2.1).contains(&r)),
            _ => false,
        })
    }
}

// load-plan

/// A plan of replicas for a peak, checked with one replica lost.
struct Plan {
    peak: f64,
    /// Growth in percent.
    growth: u32,
    target: f64,
    spare: u32,
    capacity: f64,
}

impl Plan {
    fn new(spec: &FigureSpec) -> Self {
        Self {
            peak: f64::from(stop(spec.number("peak", PEAK) * 10.0, 5, 40)) / 10.0,
            growth: stop(spec.number("growth", GROWTH * 100.0) / 5.0, 0, 10) * 5,
            target: f64::from(stop(spec.number("target", 1.0) * 20.0, 10, 20)) / 20.0,
            spare: stop(spec.number("spare", 0.0), 0, 2),
            capacity: spec.number("cap", CAPACITY),
        }
    }

    fn design(&self) -> f64 {
        self.peak * (1.0 + f64::from(self.growth) / 100.0)
    }

    fn replicas(&self) -> u32 {
        replicas(self.design(), self.capacity, self.target, self.spare)
    }

    fn survives(&self) -> bool {
        f64::from(self.replicas() - 1) * self.capacity >= self.design() - 1e-9
    }

    fn cheapest(&self) -> u32 {
        replicas(self.design(), self.capacity, 1.0, 1)
    }

    /// The load on each replica left, at the grown peak with one lost, as a
    /// share of its capacity at the objective.
    fn load_lost(&self) -> f64 {
        let left = f64::from(self.replicas().saturating_sub(1));
        if left == 0.0 {
            f64::INFINITY
        } else {
            self.design() / (left * self.capacity)
        }
    }

    fn normal(&self) -> f64 {
        self.peak / (f64::from(self.replicas()) * self.capacity)
    }
}

impl Figure for Plan {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = self.replicas();
        svg.text((8.0, 16.0), "lf-bold", &format!("{r} replicas"));
        svg.text(
            (392.0, 16.0),
            "lf-small lf-end lf-muted",
            &format!("one lost at {} a second", tidy(self.design(), 2)),
        );
        let load = self.load_lost();
        for i in 0..r {
            let (col, row) = (f64::from(i % 16), f64::from(i / 16));
            let (x, y) = (8.0 + 24.0 * col, 30.0 + 30.0 * row);
            if i == r - 1 {
                svg.rect((x, y, 20.0, 24.0), 2.0, "lf-box lf-dash");
                svg.line((x + 3.0, y + 3.0), (x + 17.0, y + 21.0), "lf-bad-line");
                svg.line((x + 17.0, y + 3.0), (x + 3.0, y + 21.0), "lf-bad-line");
            } else {
                svg.rect((x, y, 20.0, 24.0), 2.0, "lf-box");
                let h = 24.0 * load.min(1.0);
                let class = if load > 1.0 + 1e-9 {
                    "lf-fill-bad"
                } else {
                    "lf-fill-good"
                };
                svg.rect((x, y + 24.0 - h, 20.0, h), 2.0, class);
            }
        }
        let lines = [
            format!(
                "planned peak {} × {} = {} a second",
                tidy(self.peak, 1),
                tidy(1.0 + f64::from(self.growth) / 100.0, 2),
                tidy(self.design(), 2)
            ),
            format!(
                "⌈{} ÷ ({} × {})⌉ + {} spare = {} replicas",
                tidy(self.design(), 2),
                tidy(self.capacity, 2),
                tidy(self.target, 2),
                self.spare,
                r
            ),
            format!(
                "one lost: {} × {} = {} a second left",
                r - 1,
                tidy(self.capacity, 2),
                tidy(f64::from(r - 1) * self.capacity, 2)
            ),
            if self.survives() {
                "meets the objective with one lost".to_owned()
            } else {
                "misses the objective with one lost".to_owned()
            },
            format!("today's peak uses {} of the fleet", pct(self.normal())),
            format!(
                "{} GPU-hours a day; the cheapest that survives: {}",
                grouped(u128::from(r * 24)),
                self.cheapest()
            ),
        ];
        for (j, line) in lines.iter().enumerate() {
            let class = if j == 3 {
                if self.survives() {
                    "lf-small lf-good lf-bold"
                } else {
                    "lf-small lf-bad lf-bold"
                }
            } else {
                "lf-small"
            };
            svg.text((8.0, 186.0 + 22.0 * j as f64), class, line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "peak",
                "Today's peak",
                (0.5, 4.0, 0.1),
                self.peak,
                format!("{} a second", tidy(self.peak, 1)),
            ),
            slider(
                "growth",
                "Growth",
                (0.0, 50.0, 5.0),
                f64::from(self.growth),
                format!("{}%", self.growth),
            ),
            slider(
                "target",
                "Target utilisation",
                (0.5, 1.0, 0.05),
                self.target,
                tidy(self.target, 2),
            ),
            pick("spare", "Spares", &["none", "1", "2"], self.spare as usize),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("peak") {
            self.peak = f64::from(stop(v * 10.0, 5, 40)) / 10.0;
        } else if let Some(v) = action.set("growth") {
            self.growth = stop(v / 5.0, 0, 10) * 5;
        } else if let Some(v) = action.set("target") {
            self.target = f64::from(stop(v * 20.0, 10, 20)) / 20.0;
        } else if let Some(o) = action.picked("spare") {
            self.spare = (o as u32).min(2);
        }
    }

    fn readout(&self) -> String {
        format!(
            "For a peak of {} a second grown by {}% to {}, at {} a second a replica and a target of {}, the plan is {} replicas with {} spare; with one lost the rest carry {} a second, so it {} the objective, and today's peak uses {} of the fleet.",
            tidy(self.peak, 1),
            self.growth,
            tidy(self.design(), 2),
            tidy(self.capacity, 2),
            tidy(self.target, 2),
            self.replicas(),
            self.spare,
            tidy(f64::from(self.replicas() - 1) * self.capacity, 2),
            if self.survives() { "meets" } else { "misses" },
            pct(self.normal()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "survive" => flag(value, self.survives()),
            "cheapest" => flag(value, self.survives() && self.replicas() == self.cheapest()),
            "peak" => is(value, self.peak),
            "growth" => is(value, f64::from(self.growth)),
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
        let lesson = loadtest();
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
            if matches!(step, Step::Text { .. } | Step::Do { .. }) {
                texts += 1;
                assert!(texts <= 2, "three texts in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(steps.get(i + 1), Some(Step::Question(_))), "{i}");
            }
        }
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains("PLACEHOLDER") && !all.contains("RUN_"));
        assert!(!all.contains('—'), "an em dash");
        assert!(all.contains("Next: the lab, Serve, batch, overload, measure."));
    }

    #[test]
    fn the_numbers_of_the_text() {
        // The worked case: the closed loop sees 1 ms, the truth is 9.1 s.
        let hand = measure(HAND_RATE, HAND_AT, HAND_STALL);
        assert_eq!(hand.closed.len(), 10_000);
        assert!((nearest(&hand.closed, 0.99) - 0.001).abs() < 1e-9);
        assert!((nearest(&hand.closed, 0.9999) - 0.001).abs() < 1e-9);
        assert!((hand.closed[9_999] - 10.001).abs() < 1e-6);
        assert!((nearest(&hand.open, 0.99) - 9.101).abs() < 1e-6);
        assert_eq!(hand.corrected.len(), 10_999);
        assert!((nearest(&hand.corrected, 0.99) - 8.911).abs() < 1e-6);
        // Closed rate by Little's law.
        assert!((closed_rate(20.0, 2.0, 3.0) - 4.0).abs() < 1e-12);
        assert!((closed_rate(20.0, 8.0, 3.0) - 20.0 / 11.0).abs() < 1e-12);
        // The hold: 5 000 requests at 2 a second.
        assert!((hold_seconds(50.0, 0.99, 2.0) - 2500.0).abs() < 1e-6);
        // GPU-seconds of a help-desk request.
        assert!((gpu_ms(400.0, 250.0) - 1682.5).abs() < 1e-9);
        assert!((PER_OUTPUT - 6.25).abs() < 1e-12);
        // Replicas: 2.4 ÷ 0.1875 = 12.8, so 13 + 1.
        assert_eq!(replicas(2.4, 0.25, 0.75, 1), 14);
        assert_eq!(replicas(2.4, 0.5, 0.75, 1), 8);
        assert_eq!(replicas(2.4, 0.25, 1.0, 1), 11);
        assert_eq!(replicas(2.4, 0.25, 0.95, 0), 11);
        // The curve's capacity at the objective is the constant of the plan.
        let c = Curve::new(&fig("load-curve"));
        assert_eq!(c.best(), Some(5));
        assert!((f64::from(c.best().unwrap()) * 0.05 - CAPACITY).abs() < 1e-12);
    }

    #[test]
    fn the_run_is_the_program() {
        for part in [
            "fn server(",
            "fn closed(",
            "fn open(",
            "thread::sleep(STALL)",
        ] {
            assert!(PROGRAM.contains(part), "{part}");
        }
        assert!(RUN.contains("open, from schedule") && RUN.contains("closed, 2 users"));
    }

    #[test]
    fn omission_hides_a_stall_and_shows_it() {
        let mut f = Omission::new(&fig("load-omission"));
        assert!(!f.reached("hidden=1"));
        f.act(&set("stall", 1.0));
        assert!(!f.reached("hidden=1"), "1 s is at the p99's edge");
        f.act(&set("stall", 2.0));
        assert!(f.reached("hidden=1"));
        f.act(&choose("rate", 0));
        assert!(f.reached("hidden=1&rate=10"));
        f.act(&set("stall", 20.0));
        f.act(&set("at", 80.0));
        let p = f.p99s();
        assert!(p[0] <= 0.002 && p[2] > 18.0 && p[1] > 17.0, "{p:?}");
        let svg = f.draw();
        assert!(svg.contains("stall 20 s") && svg.contains("lf-bad-line"));
        assert!(f.readout().contains("the open loop, the truth"));
        // The true p99 is about the stall less 1% of the run, at either rate.
        for rate in [10.0, 100.0] {
            for stall in [3.0, 5.0, 10.0] {
                let t = nearest(&measure(rate, 40.0, stall).open, 0.99);
                assert!((t - (stall - 1.0)).abs() < 0.11, "{rate} {stall} {t}");
            }
        }
    }

    #[test]
    fn the_curve_has_a_knee() {
        let mut c = Curve::new(&fig("load-curve"));
        assert!(!c.reached("best=1"));
        c.act(&set("rate", CAPACITY));
        assert!(c.reached("best=1"));
        let p = c.points.clone();
        // Throughput follows the offered rate, then stops near 0.5.
        assert!((p[3].throughput - 0.2).abs() < 0.01);
        assert!(p[19].throughput > 0.49 && p[19].throughput < 0.51);
        assert!(p[11].throughput - p[10].throughput < 0.01);
        // Bounded: refusals beyond capacity; unbounded: none, and a huge p95.
        assert!(p[19].refused > 0.4 && p[19].p95.is_infinite());
        c.act(&choose("queue", 1));
        assert!(c.points[19].refused == 0.0 && c.points[19].p95 > 10_000.0);
        assert!(c.reached("best=1&queue=unbounded"));
        assert!(c.draw().contains("objective 3 s"));
        assert!(c.readout().contains("0.25 a second offered"));
    }

    #[test]
    fn two_mixes_can_differ_twofold() {
        let mut m = Mix::new(&fig("load-mix"));
        assert!(!m.reached("twice=1"));
        assert!((m.ratio() - 1.0).abs() < 1e-12);
        m.act(&choose("ap", 2));
        m.act(&choose("ao", 0));
        m.act(&choose("bp", 0));
        m.act(&choose("bo", 1));
        assert!(m.reached("twice=1"), "{}", m.ratio());
        // The help desk's mix is near its means.
        let h = side(1, 1);
        assert!((h.prompt - 400.0).abs() < 20.0 && (h.answer - 250.0).abs() < 15.0);
        assert!(m.draw().contains("Mix B") && m.readout().contains("times"));
    }

    #[test]
    fn the_plan_survives_a_lost_replica() {
        let mut p = Plan::new(&fig("load-plan"));
        assert_eq!(p.replicas(), 10);
        assert!(!p.survives());
        let goal = "peak=2&growth=20&survive=1&cheapest=1";
        assert!(!p.reached(goal));
        p.act(&choose("spare", 2));
        assert!(p.reached("survive=1") && !p.reached(goal));
        p.act(&choose("spare", 1));
        assert!(p.reached(goal));
        p.act(&choose("spare", 0));
        p.act(&set("target", 0.95));
        assert!(p.reached(goal));
        p.act(&set("peak", 4.0));
        p.act(&set("growth", 50.0));
        p.act(&set("target", 0.5));
        p.act(&choose("spare", 2));
        assert_eq!(p.replicas(), 50);
        assert!(p.draw().contains("50 replicas"));
        assert!(p.readout().contains("meets"));
    }
}
