//! The lab: a failure drill at a terminal.
//!
//! Its material is under `learn/labs/capstone`: three short Rust programs
//! with no dependencies. `serve` is Drukte's forecast server in small (two
//! workers, a queue of 20, exponential service times with a mean of 20 ms,
//! 503 when the queue is full, Prometheus metrics, faults on a control
//! path); `load` is an open-loop load generator with a closed-loop mode;
//! `budget` reads two scrapes and an objective. Every output the lab quotes
//! came from running them on a 2-core ARM server with 12 GB, shared with
//! other work, on 9 December 2026, on 127.0.0.1 only. Every step was run
//! there; none was run on macOS. It keeps the numbers and words of the
//! lessons "The serving path" and "Operations: metrics, alerts, a failure
//! drill", whose sources
//! (the SRE book and Workbook, the Prometheus documentation at v3.16.0,
//! RFC 9110, the README of wrk2) it relies on through them. The tests below
//! compute every number the questions use, replay the load generator's
//! schedule, and check the queueing figures against Erlang's C formula.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

#[allow(clippy::too_many_lines)]
fn lab() -> Lesson {
    Lesson::new("capstone", "lab", "A failure drill at a terminal", 90)
        .lab()
        .summary("Run a small forecast server with a bounded queue, read its metrics, measure its capacity with an open-loop load and see what a closed-loop one hides, overload it, then plan and run a failure drill: a hypothesis first, a fault injected under steady load, the budget it spent and its burn rate from two scrapes, and a record written up for the report.")
        .text(
            "This lab is the operations lesson at a terminal. You run one replica of Drukte's serving path on your own machine, measure it, overload it, and then do what a drill does: write down what you expect, break one thing on purpose for a few seconds, and count what it cost against an objective.

The material is three short programs in Rust, with no dependencies. `serve` answers forecasts with two workers and a queue of at most 20 waiting requests; each answer takes a service time drawn from an exponential distribution with a mean of 20 ms, the serving lesson's 20 ms of work, here a sleep that stands for the work, so the machine's own speed hardly matters. It refuses with 503 when the queue is full, shows its metrics in Prometheus's text format, and takes a fault on a local control path. `load` sends requests at random at a rate you choose, from a seed. `budget` reads two scrapes of the metrics and an objective.

Everything runs on `127.0.0.1`, for seconds at a time, in a few tens of MB. The programs use only Rust's standard library, so they build on macOS as on Linux; you need `cargo` and `curl`. The outputs shown were measured on **9 December 2026 on a 2-core ARM server with 12 GB**, shared with other work at the time. The schedule of requests comes from a seed, so your counts of requests sent will be the same as these; the service times come from a seed too, but which request gets which depends on timing, and your milliseconds will differ from these. The questions never ask for them.

You need two terminals: one for `serve`, one for everything else.",
        )
        .task(
            r#"**Get the lab, build it and read it.** From the root of the repository, copy the lab out, so that what you change is yours:

```bash
cp -r learn/labs/capstone ~/capstone-lab
```

```bash
cd ~/capstone-lab
```

```bash
cargo build --release
```

Now read the four files, a few minutes each; `README.md` lists what each holds. In `src/bin/serve.rs`, find three things. `handle`, on the thread that accepts connections: a forecast goes to the back of the queue, unless the queue already holds `bound` requests, in which case it is answered with 503 and `Retry-After: 1` at once, without waiting for a worker. `work`, the loop of each of the two workers: take the oldest request, sleep a draw from the exponential distribution with a mean of 20 ms (300 ms more while a `slow` fault is on), answer. And `answer`, which times every forecast from its arrival to its answer and counts it in the metrics by its status code. In `src/bin/load.rs`, find where the schedule is drawn before anything is sent, and the two ways of sending it: a thread for each request at its due time (open loop), or a few clients that each wait for an answer (`--closed`)."#,
        )
        .task(
            r#"**Start the server and ask it once.** In the first terminal:

```bash
./target/release/serve
```

```
serve on 127.0.0.1:28471: 2 workers, a queue of 20, service times exponential with a mean of 20 ms, seed 1
```

If the port is taken on your machine, add `--port` and another number above 20000, and give `load` the same `--port`. In the second terminal, ask for station 112 at hour 8 of the week, Monday 08:00, the serving lesson's request:

```bash
curl -s 'http://127.0.0.1:28471/forecast?station=112&hour=8'
```

```
{"station": 112, "hour_of_week": 8, "checkins": 27.5, "model": "lab-1"}
```

Ask for a station that does not exist, then read the metrics:

```bash
curl -s 'http://127.0.0.1:28471/forecast?station=500&hour=8'
```

```
{"error": "station 0-399, hour 0-167"}
```

```bash
curl -s http://127.0.0.1:28471/metrics
```

```
# HELP drukte_requests_total Forecast requests answered, by status code.
# TYPE drukte_requests_total counter
drukte_requests_total{code="200"} 1
drukte_requests_total{code="400"} 1
# HELP drukte_request_duration_seconds Time from a request's arrival to its answer.
# TYPE drukte_request_duration_seconds histogram
drukte_request_duration_seconds_bucket{code="200",le="0.005"} 0
drukte_request_duration_seconds_bucket{code="200",le="0.01"} 0
drukte_request_duration_seconds_bucket{code="200",le="0.025"} 1
...
drukte_request_duration_seconds_bucket{code="200",le="0.2"} 1
...
drukte_request_duration_seconds_bucket{code="200",le="+Inf"} 1
drukte_request_duration_seconds_sum{code="200"} 0.0169
drukte_request_duration_seconds_count{code="200"} 1
drukte_request_duration_seconds_bucket{code="400",le="0.005"} 1
...
# HELP drukte_queue_length Forecast requests waiting for a worker.
# TYPE drukte_queue_length gauge
drukte_queue_length 0
```

(The server's, shortened where `...` stands.) Each metric has one `TYPE` line before its samples: a **counter**, a **histogram** and a **gauge**, the three types of the operations lesson, in its text format `version=0.0.4`. The histogram is split by `code` as well, the split that lesson asked for: the 400 was answered in well under 5 ms, and without the label it would sit in the lowest bucket as if it were a fast answer. The 200 took 16.9 ms, one draw of the service time. Leave the server running."#,
        )
        .multi(
            "types",
            "Which of `serve`'s series can be lower at one scrape than at the scrape before, while the server keeps running?",
            &[
                "`drukte_requests_total{code=\"200\"}`",
                "`drukte_request_duration_seconds_bucket{code=\"200\",le=\"0.2\"}`",
                "`drukte_request_duration_seconds_count{code=\"200\"}`",
                "`drukte_queue_length`",
                "`drukte_request_duration_seconds_sum{code=\"200\"}`",
            ],
            &[3],
            "Only the gauge. The queue fills and empties, so its value goes up and down, and its value now is what you read. The others count things that happened: answers, answers within 0.2 s, seconds spent answering. Each only grows while the process lives, and falls to zero only when it restarts, which is the rule of a counter, and of a histogram's buckets, count and sum (the sum could fall only if an observation were negative, and a duration never is).

That is what makes two scrapes enough for an indicator: the second value minus the first is what happened between them, which is exactly what `budget` will compute. For the gauge that difference means nothing.",
        )
        .number(
            "capacity",
            "Predict before the next task. `serve` has 2 workers, and a service takes 20 ms on average. How many requests a second can it answer at most, held over time?",
            100.0,
            "requests a second",
            "One worker finishes 1 ÷ 0.020 s = 50 a second, the μ of the serving lesson, and two finish 100. That is the rate at which both are busy all the time: utilisation ρ = λ ÷ (c μ) = 1 at 100 a second.

So the next task's 25%, 50%, 75% and 90% of it are 25, 50, 75 and 90 requests a second. The capacity says nothing yet about the objective: the serving lesson's queueing showed that a replica breaks a 99th percentile objective long before it is busy all the time.",
        )
        .hint("One worker does 1 ÷ 0.020 s requests a second. There are two.")
        .task(
            r#"**Measure one replica at 25%, 50%, 75% and 90% of its capacity.** With the server still running, send 25 requests a second for 20 seconds, open loop:

```bash
./target/release/load --rate 25 --seconds 20
```

```
open loop: 25 a second for 20 s from seed 1: 530 scheduled, 530 sent
answers by status: 200: 530
200s, timed from the scheduled send: p50 14.9 ms  p90 45.0 ms  p99 93.3 ms  max 122.4 ms  mean 21.4 ms
answered 200 within 200 ms: 530 of 530 sent, 100.00%
```

Then 50, 75 and 90, restarting the server before each (Ctrl-C, then start it again), so that each run starts as these did:

```bash
./target/release/load --rate 90 --seconds 20
```

On the server, one run of each, restarted before each (the percentiles are of the requests answered with 200, by nearest rank, timed from each request's scheduled send):

```
rate   sent   p50       p90        p99        max        mean      within 200 ms
25     530    14.9 ms   45.0 ms    93.3 ms    122.4 ms   21.4 ms   100.00%
50     969    18.3 ms   58.3 ms    108.9 ms   136.0 ms   25.9 ms   100.00%
75     1488   30.5 ms   89.4 ms    153.7 ms   217.2 ms   40.0 ms   99.87%
90     1802   56.7 ms   156.4 ms   227.0 ms   301.6 ms   73.0 ms   97.23%
```

The counts sent are the same on your machine: the schedule is drawn from seed 1 before anything is sent. Draw p50, p99 and the mean against the rate. From 25% to 75% the mean went from 21.4 to 40.0 ms, 19 ms more; the 99th percentile went from 93.3 to 153.7 ms, 60 ms more, and at 90% it passed 200 ms: only 97.23% of the answers came within 200 ms, against an objective of 99%. Even at 25% the 99th percentile is 93 ms, four and a half times the mean: an exponential service time has a long tail of its own (its 99th percentile is ln 100 × 20 ms = 92 ms). Set them beside the formulas of the serving lesson for two servers sharing a queue (M/M/2, Erlang's C formula, no bound on the queue): a mean of 21.3, 26.7, 45.7, 105.3 ms and a 99th percentile of 95, 113, 194, 467 ms at the four rates. From 75% up the runs come out below the formulas: each starts with an empty queue and lasts 20 s, which is short for a queue so near capacity to reach its long-run tail, and the bound of 20 caps any wait at about 20 × 10 ms (at 90% a request or two may be refused). Your numbers will differ, more so on a busy machine, since a sleep is woken a little late when the cores are taken; the shape will not."#,
        )
        .choice(
            "tail",
            "In those runs, why does the 99th percentile climb well before the mean does?",
            &[
                "Because the percentiles are measured from the scheduled time and the mean is not",
                "Because a request waits only when both workers are busy. At 50% that is one request in three, and most of those wait briefly, so the mean, made mostly of requests that never waited, barely moves; the slowest 1% are exactly the ones that arrived behind a queue, and the queue's length grows as 1 ÷ (1 − ρ)",
                "Because the service time itself grows with the load: the sleeps get longer as the server gets busier",
                "Because of measurement noise: with more requests, the 99th percentile is estimated less precisely",
            ],
            1,
            "Erlang's C formula gives the chance that an arrival waits with two workers: 10% at 25% busy, 33% at 50%, 64% at 75%, 85% at 90%. The mean averages over everyone, and at low load almost everyone found a free worker and took only their own service time. The 99th percentile is the slowest one request in a hundred, and that one always met a queue: it moves as soon as queues form at all, and the waiting time of those who wait grows as 1 ÷ (c μ − λ).

The service times do not change with the load: each is a sleep drawn from the same distribution. Both the mean and the percentiles are timed from the same scheduled sends, and noise moves a percentile both ways, not steadily up. This is why the serving lesson planned capacity from the 99th percentile and not from the mean.",
        )
        .choice(
            "closed",
            "Predict before the next task. You send 120 a second for 10 seconds, 120% of capacity, once open loop and once with `--closed`: 4 clients, each sending its next request only when its last is answered, timed from the real send. What will the closed-loop run report, compared with the open-loop one?",
            &[
                "The same percentiles and the same refusals: the server is equally overloaded either way",
                "More 503s, because the clients send again at once after each answer",
                "Fewer requests sent than scheduled, no 503 at all, and a 99th percentile not far above the service time's: the clients never have more than 4 requests outstanding, so the queue never holds more than 2 and never fills. The server looks healthy at a load it cannot carry, because the tester slowed down with it",
                "It reports nothing: a closed-loop client times out at 120% and gives up",
            ],
            2,
            "With 4 clients there are never more than 4 requests in the server: 2 in service and at most 2 waiting. The queue of 20 never fills, so nothing is refused, and no request waits behind more than 2 others. The clients can only send as fast as answers come back, about 100 a second at best, so they fall behind the schedule and send fewer than the 1 200 or so it holds; the requests they did not send are the ones that would have waited. That is coordinated omission, as the serving lesson quoted from the README of wrk2: the tester avoids measuring during the high latency it causes.

Open loop, the schedule is kept whatever happens, so the queue fills, the excess is refused with 503, and the requests that got in wait behind up to 20 others.",
        )
        .task(
            r#"**Overload, closed loop and open loop.** Restart the server first (Ctrl-C, then start it again), so that each run begins with an empty queue. Then:

```bash
./target/release/load --rate 120 --seconds 10 --closed
```

```
closed loop, 4 clients, each waiting for its answer: 120 a second for 10 s from seed 1: 1176 scheduled, 1060 sent
answers by status: 200: 1060
200s, timed from the real send: p50 32.9 ms  p90 69.3 ms  p99 116.8 ms  max 152.5 ms  mean 37.6 ms
answered 200 within 200 ms: 1060 of 1060 sent, 100.00%
```

Restart the server, and the same schedule open loop:

```bash
./target/release/load --rate 120 --seconds 10
```

```
open loop: 120 a second for 10 s from seed 1: 1176 scheduled, 1176 sent
answers by status: 200: 1063, 503: 113
200s, timed from the scheduled send: p50 143.3 ms  p90 224.9 ms  p99 275.1 ms  max 303.2 ms  mean 141.7 ms
answered 200 within 200 ms: 885 of 1176 sent, 75.26%
```

(Both the server's.) The same schedule of 1 176 requests. The closed-loop tester sent 1 060 of them, had no refusal, and reported a 99th percentile of 116.8 ms with every answer within 200 ms: a healthy server. It is wrong because the 116 requests it never sent, and the waits the others would have had behind them, are exactly the overload it was asked to measure. Open loop, the same server at the same rate refused 113 requests with 503 and answered 178 (1 063 answered, 885 of them in time) more than 200 ms late. Your closed-loop run will send a different number, since it depends on how fast your server answers; the open-loop one sends all of them, on every machine."#,
        )
        .number(
            "wait",
            "Predict before the next task. During that overload the queue sits full: a request that gets in finds about 20 others ahead of it. Two workers finish one request every 10 ms on average. About how long does it wait before a worker takes it, in ms?",
            200.0,
            "ms",
            "20 requests ahead, finished at 100 a second, one every 10 ms: 20 × 10 ms = 200 ms of waiting, and then its own service, 20 ms on average. So every request that got in while the queue was full was answered after more than 200 ms, beyond the objective: work done for answers that came too late.

With a queue of 5 the wait is about 5 × 10 ms = 50 ms, and the answers come in time. The price is a few more refusals: with only 5 places, a burst of arrivals is refused even when the workers are about to be free, so they sometimes stand idle. A deep queue buys answers that come too late to use, which is why the SRE book's chapter on cascading failures advises queues that are small against the thread pool.",
        )
        .hint("Requests ahead of it, times the average time between two finishes when both workers are busy.")
        .task(
            r#"**The queue bound's part.** Stop the server and start it with a queue of 5:

```bash
./target/release/serve --queue 5
```

Then send the same overload, open loop:

```bash
./target/release/load --rate 120 --seconds 10
```

```
open loop: 120 a second for 10 s from seed 1: 1176 scheduled, 1176 sent
answers by status: 200: 965, 503: 211
200s, timed from the scheduled send: p50 40.0 ms  p90 82.0 ms  p99 130.7 ms  max 158.4 ms  mean 44.8 ms
answered 200 within 200 ms: 965 of 1176 sent, 82.06%
```

Set it beside the run with a queue of 20 (both the server's):

```
queue   refused (503)   answered   in time   late   p99 of the 200s
20      113             1063       885       178    275.1 ms
5       211             965        965       0      130.7 ms
```

With a queue of 20, 113 requests were refused and 178 answered late: 885 in time. With 5, 211 were refused and none late: 965 in time, 80 more good answers from the same workers at the same load. The 178 late answers were work done for nothing, and the work held the workers while requests that could still have been answered in time waited behind them. The bound sets the longest wait, about bound × 10 ms here, so choose it from the objective: 200 ms. A request that finds the queue full waits for about bound + 1 finishes, 10 ms apart, then its own service; with the spread of both, about 6 places keep 99% of such requests within 200 ms, and 10 already let about 5% through late (a simulation of this model, not a run of the lab). Your counts will differ a little, the direction will not. Restart the server with its default queue of 20 for the drills."#,
        )
        .text(
            "**The objective, before the drill.** The drill's objective is the serving lesson's latency objective, the whole of it, since on 127.0.0.1 there is no network to spend 50 ms of it on: **99% of requests answered with 200 within 200 ms**. A 503 is not a good answer, however fast; this lab counts it as bad, as the operations lesson's availability indicator counts every 5xx. The histogram can count \"within 200 ms\" exactly, because 0.2 is one of its bounds.

The drill runs a steady 50 requests a second for 40 seconds, half the replica's capacity, where the last measurements kept every answer within 200 ms. Fifteen seconds in, a `slow` fault adds 300 ms to every service that starts in the next 4 seconds. Before you run it, work out what the run may spend.",
        )
        .number(
            "budget",
            "The drill's run sends about 2 000 requests (50 a second for 40 s). Against the objective of 99% within 200 ms, how many of them may be bad before the run has spent its whole error budget?",
            20.0,
            "requests",
            "1% of 2 000 = 20 requests. The schedule from seed 7 holds 2 031 requests, so `budget` will put the allowance at 20.31.

At 50 a second that is 0.4 s of complete failure. A fault of 4 s will spend the run's budget about ten times over: a drill on a window this short always overspends it. What counts is the budget it was planned against, the 30-day budget of the operations lesson, against which the same fault is a speck. The next steps compute both.",
        )
        .hint("1% of the requests the run sends.")
        .task(
            r#"**Write the hypothesis first.** Before you run anything, write the drill's plan into a file, `drill-1.md`, in the form of the operations lesson's Drill 1. Fill in each line yourself; the parts in angle brackets are yours to decide:

```bash
touch drill-1.md
```

```
Drill 1: a slow dependency, 4 s.
Steady state: load at 50 a second, open loop, seed 7; every answer within 200 ms, no 503.
Hypothesis: while services are 300 ms slower, <which requests are late, which refused>;
  within <how long> of the fault's end, answers are back within 200 ms;
  the run's latency indicator ends near <your figure>%, the bad share <your figure> times the 1% allowed.
Blast radius: one server on 127.0.0.1; nothing else reads it.
Abort: <the condition on which you stop, and how>.
Injection: /fault?kind=slow&seconds=4, 15 s into a 40 s run.
Budget: the run's 99% within 200 ms allows <your figure> bad requests; against Drukte's
  30 days at 99% (540 000 bad requests) this drill may spend <your limit>.
```

(Open the file in any editor.) The hypothesis must be able to be wrong: a number you can compare with what `budget` will print. A fault that ends by itself is already an abort condition of its own; write down the one you would use if it did not, such as stopping `load` with Ctrl-C."#,
        )
        .task(
            r#"**Run the drill.** With the server freshly started in the first terminal, scrape before, start the load in the background, inject the fault 15 s in, wait for the load to finish, and scrape after. In the second terminal, one command at a time:

```bash
curl -s http://127.0.0.1:28471/metrics > before.txt
```

```bash
./target/release/load --rate 50 --seconds 40 --seed 7 > drill-load.txt &
```

```bash
sleep 15
```

```bash
curl -s 'http://127.0.0.1:28471/fault?kind=slow&seconds=4'
```

```
fault slow for 4 s
```

```bash
wait
```

```bash
curl -s http://127.0.0.1:28471/metrics > after.txt
```

```bash
cat drill-load.txt
```

```
open loop: 50 a second for 40 s from seed 7: 2031 scheduled, 2031 sent
answers by status: 200: 1864, 503: 167
200s, timed from the scheduled send: p50 19.8 ms  p90 66.5 ms  p99 2241.0 ms  max 3522.1 ms  mean 73.2 ms
answered 200 within 200 ms: 1817 of 2031 sent, 89.46%
```

(The server's, and its first terminal printed `15.3 s: fault slow for 4 s`, the seconds since the server started: yours counts from when you started it.) Look at the counts by status: during the fault, 167 requests were refused with 503 once the queue was full, and 47 were answered with 200 but late, the slowest after 3.5 s. A request that got in found up to 20 ahead of it, each taking 300 ms more, two at a time: about 20 × 160 ms = 3.2 s of waiting. The median hardly moved, 19.8 ms; the 99th percentile went from about 0.1 s to 2.2 s. A fault of 4 s in 40 is a tenth of the run, and a tenth is more than the slowest 1%, so it is the tail that shows it."#,
        )
        .number(
            "burn",
            "Predict before the next task. Say every request that arrives during the 4 s of the fault is bad, and every other request of the 40 s run is good. What burn rate does the run show against 99% within 200 ms?",
            10.0,
            "",
            "The error ratio is 4 s ÷ 40 s = 10%, and the objective allows 1%, so the burn rate is 10% ÷ 1% = 10. Over the run itself that is also the share of its own budget spent, 1 000%: over the window a budget is counted for, the budget spent is the burn rate.

What you will measure is a little higher than the prediction: the requests still in the queue when the fault ends waited behind 300 ms services, and those just after wait behind them in turn, so the fault's shadow is a little longer than the fault. Against 30 days of Drukte it is nothing: 200-odd bad requests of a budget of 540 000.",
        )
        .hint("The share of the run's time the fault lasted, divided by the share of requests the objective allows to be bad.")
        .task(
            r#"**Count what it cost.** Give `budget` the two scrapes, the objective, the bound, and, with `--period`, Drukte's 30 days of requests from the operations lesson (1 800 000 a day, 54 000 000 in 30 days):

```bash
./target/release/budget before.txt after.txt --objective 99 --within 0.2 --period 54000000
```

```
between the scrapes: 2031 forecast requests (200: 1864, 503: 167)
objective: 99% answered with 200 within 0.2 s
good 1818, bad 213: indicator 89.51%
error budget of these 2031 requests: 1.0% of them, 20.31; spent 1048.7% of it
burn rate: 10.49 (an error ratio of 10.49% against 1.0% allowed)
against the budget of a period of 54000000 requests (540000): spent 0.0394%
```

(The server's.) 213 bad against the 200 of the prediction, a burn rate of 10.49 against 10: the 167 refused and 46 answered late by the server's clock (`load` counted 47 by its own, from the scheduled send, which starts a little earlier), some of them in the fault's shadow after it ended. Against Drukte's 30 days it spent 0.04% of the budget. Both numbers are right; they answer different questions. The run's burn rate says how fast the budget went while the fault lasted; the period's share says what the drill cost. Now write what you saw into `drill-1.md`, under the hypothesis, line by line: what held, what did not, and the number beside your prediction.

`budget` refuses a bound the histogram does not have:

```bash
./target/release/budget before.txt after.txt --objective 99 --within 0.25
```

```
between the scrapes: 2031 forecast requests (200: 1864, 503: 167)
0.25 s is not a bound of the histogram: it cannot say how many were within it
```

A histogram can count up to its bounds and nothing finer, which is why 0.2 was chosen as one before the first request was served."#,
        )
        .about(
            "page",
            "The Workbook's fast-burn page at a 1-hour window fires when the hour's burn rate passes 14.4 (and its 5-minute window does too). Drukte's latency objective is 99%; say its traffic is steady. A fault makes every request bad from a clean start. After how many minutes does the 1-hour window pass 14.4?",
            8.64,
            0.05,
            "min",
            "The rule wants the hour's error ratio above 14.4 × 1% = 14.4%. With every request bad from a clean start, after t minutes the hour's ratio is t ÷ 60, which passes 0.144 at t = 8.64 minutes: the operations lesson's (1 − objective) ÷ error ratio × window × burn rate = 0.01 ÷ 1 × 60 × 14.4. The 5-minute window passes 14.4% after 43 s, so the hour decides.

So this drill's 4 s would never have paged, and should not: its burn over the hour is 4 ÷ 3 600 ÷ 1% = 0.11, and even its 5-minute window, at 4 ÷ 300 ÷ 1% = 1.3, is far below 14.4. A page fires when 2% of the month's budget has gone in an hour; this drill spent well under a thousandth of it. A drill longer than about nine minutes, at this objective, would wake the person on call, which is one more reason to plan its length and its abort before it starts.",
        )
        .hint("The hour's error ratio grows as t ÷ 60 when every request is bad. When does it pass 14.4 × 1%?")
        .choice(
            "blind",
            "Predict before the last drill. A `stop` fault closes the server's listening socket for 4 s; requests already in the queue are still answered. You run the same drill with `stop` instead of `slow`. What will `budget`, reading the server's own scrapes, report?",
            &[
                "About 200 bad requests, as for `slow`: the same 4 s at the same rate",
                "That the server restarted, since its counters went down",
                "Almost nothing bad: the requests sent during the stop were refused by the operating system before the server saw them, so they are in none of its counters. `load` reports them as `no answer`, about 200 of them; the server's metrics have a blind spot exactly the size of the outage",
                "More bad requests than `slow`, since a stopped server answers nothing at all",
            ],
            2,
            "A server counts what reaches it. While the socket is closed, a connection is refused by the kernel and never becomes a request, so `drukte_requests_total` does not move for it, and the indicator computed from the server's own counters stays near 100%. The process did not restart, so no counter went down. Only the client, here `load`, saw the failures.

This is the operations lesson's third drill in small: a drill passes only if the dashboards show what happened, and one that shows nothing has found a blind spot, which is a result. The fix is to measure availability where requests are sent too: at the load balancer, or with a prober that sends requests of its own.",
        )
        .task(
            r#"**A second drill of your choice.** Choose `error` (every forecast a worker takes is answered with 500 at once) or `stop` (the listening socket is closed). Write its plan in `drill-2.md` first, in the same form, then run it as before, with the server freshly started and only the fault changed:

```bash
curl -s 'http://127.0.0.1:28471/fault?kind=stop&seconds=4'
```

With `error`, use the availability objective as well: without `--within`, `budget` counts a request as good when it was answered without a 5xx code.

```bash
./target/release/budget before.txt after.txt --objective 99.5
```

On the server, with the same load and seed, the two faults gave this (`load`'s line by status, then `budget`'s indicator with `--objective 99 --within 0.2`):

```
error:  answers by status: 200: 1828, 500: 203
        good 1826, bad 205: indicator 89.91%, burn rate 10.09
        (availability at 99.5%: good 1828, bad 203: indicator 90.00%, burn rate 19.99)
stop:   answers by status: no answer 204, 200: 1827
        between the scrapes: 1827 forecast requests (200: 1827)
        good 1825, bad 2: indicator 99.89%, burn rate 0.11
```

With `error`, the server and the client agree: 203 answers with 500, about 4 s of requests, and the burn rate of the availability objective is twice the latency one's, 19.99 against 10.09, because 99.5% allows half the failures 99% does. With `stop`, `load` saw 204 requests go unanswered, and the server's scrapes saw 1 827 requests where 2 031 were sent: by its own counters the drill cost 2 late answers and nothing else. The server's first terminal said `15.3 s: fault stop for 4 s` and then `19.3 s: listening again`. Write the record into `drill-2.md`: expected, seen, when, the budget spent, and what you would change."#,
        )
        .task(
            r#"**Write the drill up as the report wants it.** The report lesson's fifth part is the drill: the record of the operations lesson, with the budget it spent. Put both drills into one section of your report, each as a short record without blame, in this form:

```bash
touch drills.md
```

```
Drill 1, <the date>: a slow dependency for 4 s under 50 requests a second, open loop.
Expected: <the hypothesis, with its numbers>.
Seen: <what load and budget printed, with the times, and on which machine>.
Spent: <bad requests> of the run's <allowance>; <share> of 30 days at 99% within 200 ms.
Would it have paged: <by arithmetic, against 14.4 over 1 hour and 5 minutes>.
What changes: <an alert, a bound, a runbook line, a metric that was missing>.

Drill 2: the same lines.
```

Every number in it must be one a stranger can repeat: name the commands, the seed, the machine, and that a sleep stood for the work. Then stop the server with Ctrl-C and make sure nothing is left listening:

```bash
curl -s http://127.0.0.1:28471/metrics
```

No output, and an exit status of 7 (`echo $?`), means no server answers there any more."#,
        )
        .text(
            "**What you can do now**

- Read a server's metrics in Prometheus's text format and name each metric's type, and why a counter needs only two scrapes.
- Predict a replica's capacity from its workers and its service time, and measure it open loop at fractions of it.
- Explain why the 99th percentile climbs before the mean, and why a closed-loop tester reports a healthy server at a load it cannot carry.
- Choose a queue bound by what it does under overload: the refusals are fixed by the excess, the bound decides how late the rest are.
- Write a drill's hypothesis with numbers before it runs, inject a fault, and compute the budget it spent, its burn rate, and whether the fast-burn rule would have paged.
- Find what a server's own counters cannot see, and write the drill's record for the report.

Next: the build, the whole platform end to end.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    /// The answer to the lab's question `key`.
    fn answer(key: &str) -> Answer {
        let id = format!("capstone.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    /// Whether `typed` is accepted as the answer to `key`.
    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// Every step's text, joined.
    fn all_text() -> String {
        lab()
            .steps
            .iter()
            .map(|s| match s {
                Step::Do { body } | Step::Text { body } => body.clone(),
                Step::Question(q) => format!("{}\n{}", q.prompt, q.explain),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The lab's generator, SplitMix64, as `src/lib.rs` has it.
    struct Rng(u64);

    impl Rng {
        fn uniform(&mut self) -> f64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
        }

        fn exponential(&mut self, mean: f64) -> f64 {
            -mean * (1.0 - self.uniform()).ln()
        }
    }

    /// How many requests `load` schedules, by the program's rules.
    fn scheduled(rate: f64, seconds: f64, seed: u64) -> usize {
        let mut rng = Rng(seed);
        let mut count = 0;
        let mut at = rng.exponential(1.0 / rate);
        while at < seconds {
            rng.uniform();
            rng.uniform();
            count += 1;
            at += rng.exponential(1.0 / rate);
        }
        count
    }

    /// Erlang's C formula: the chance an arrival waits, with `c` servers
    /// and offered load `a`.
    fn erlang_c(c: u32, a: f64) -> f64 {
        let rho = a / f64::from(c);
        let (mut term, mut sum) = (1.0, 0.0);
        for k in 0..c {
            sum += term;
            term *= a / f64::from(k + 1);
        }
        let top = term / (1.0 - rho);
        top / (sum + top)
    }

    /// The tail of time in an M/M/c system at service rate `mu`.
    fn tail(c: u32, mu: f64, lam: f64, t: f64) -> f64 {
        let wait = erlang_c(c, lam / mu);
        let th = f64::from(c) * mu - lam;
        let both = if (th - mu).abs() < 1e-9 {
            (1.0 + mu * t) * (-mu * t).exp()
        } else {
            (th * (-mu * t).exp() - mu * (-th * t).exp()) / (th - mu)
        };
        (1.0 - wait) * (-mu * t).exp() + wait * both
    }

    /// The `q` quantile of time in an M/M/c system, in ms.
    fn quantile_ms(c: u32, mu: f64, lam: f64, q: f64) -> f64 {
        let (mut lo, mut hi) = (0.0, 10.0);
        for _ in 0..100 {
            let mid = (lo + hi) / 2.0;
            if tail(c, mu, lam, mid) > 1.0 - q {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        hi * 1000.0
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "capstone.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.first(), Some(Step::Text { .. })));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                    // One command in each bash block.
                    for block in body.split("```bash\n").skip(1) {
                        let block = block.split("```").next().unwrap();
                        assert_eq!(block.trim_end().lines().count(), 1, "{block}");
                    }
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        match lab.steps.last() {
            Some(Step::Text { body }) => {
                assert!(body.starts_with("**What you can do now**"));
                assert!(body.ends_with("Next: the build, the whole platform end to end."));
            }
            _ => panic!("the lab must end with text"),
        }
        let all = all_text();
        assert!(!all.contains('@'), "a number left to fill in");
        assert!(!all.contains('\u{2014}'), "an em dash");
        assert!(all.contains("9 December 2026"));
        for program in ["serve", "load", "budget"] {
            assert!(all.contains(&format!("./target/release/{program}")));
        }
        for kind in ["slow", "error", "stop"] {
            assert!(all.contains(&format!("kind={kind}")) || all.contains(&format!("`{kind}`")));
        }
        assert!(all.contains("--closed"));
        assert_eq!(answer("types").check(&Given::Multi(vec![3])), Ok(true));
        for (key, right) in [("tail", 1), ("closed", 2), ("blind", 2)] {
            assert_eq!(answer(key).check(&Given::Choice(right)), Ok(true), "{key}");
        }
    }

    #[test]
    fn the_schedules_are_the_programs() {
        // The counts sent that the lab quotes, replayed from the seeds.
        assert_eq!(scheduled(25.0, 20.0, 1), 530);
        assert_eq!(scheduled(50.0, 20.0, 1), 969);
        assert_eq!(scheduled(75.0, 20.0, 1), 1488);
        assert_eq!(scheduled(90.0, 20.0, 1), 1802);
        let all = all_text();
        for (rate, seconds, seed) in [(120.0, 10.0, 1), (50.0, 40.0, 7)] {
            let n = scheduled(rate, seconds, seed);
            assert!(
                all.contains(&format!("{n} scheduled")),
                "{rate} {seconds} {seed}: {n}"
            );
        }
        // The forecast of station 112 at hour 8: a station of size 0.5 at 55.
        assert_eq!(112 % 8, 0);
        assert!((55.0_f64 * 0.5 - 27.5).abs() < 1e-12);
    }

    #[test]
    fn the_queueing_follows_the_formulas() {
        let mu = 1000.0 / 20.0;
        assert!(right("capacity", &format!("{}", 2.0 * mu)));
        let waits: Vec<String> = [25.0, 50.0, 75.0, 90.0]
            .iter()
            .map(|lam| format!("{:.0}", 100.0 * erlang_c(2, lam / mu)))
            .collect();
        assert_eq!(waits, ["10", "33", "64", "85"]);
        let means: Vec<String> = [25.0, 50.0, 75.0, 90.0]
            .iter()
            .map(|lam| {
                format!(
                    "{:.1}",
                    1000.0 * (erlang_c(2, lam / mu) / (2.0 * mu - lam) + 1.0 / mu)
                )
            })
            .collect();
        let p99s: Vec<String> = [25.0, 50.0, 75.0, 90.0]
            .iter()
            .map(|lam| format!("{:.0}", quantile_ms(2, mu, *lam, 0.99)))
            .collect();
        let all = all_text();
        assert!(all.contains(&means.join(", ")), "{means:?}");
        assert!(all.contains(&p99s.join(", ")), "{p99s:?}");
        // The full queue: 20 ahead, one finished every 10 ms.
        assert!(right("wait", &format!("{}", 20.0 * 1000.0 / (2.0 * mu))));
        // The excess of 120 a second over 100, for 10 s.
        assert!((10.0 * (120.0 - 2.0 * mu) - 200.0).abs() < 1e-9);
    }

    #[test]
    fn the_budget_and_the_burn() {
        // 99% within 200 ms over about 2 000 requests.
        assert!((0.01_f64 * 2000.0 - 20.0).abs() < 1e-9);
        assert!(right("budget", "20"));
        let n = scheduled(50.0, 40.0, 7);
        assert!(all_text().contains(&format!("{:.2}", 0.01 * n as f64)));
        // 4 s of a 40 s run, all bad, against 1%.
        assert!(((4.0_f64 / 40.0) / 0.01 - 10.0).abs() < 1e-9);
        assert!(right("burn", "10"));
        // Drukte's 30 days: 50 × 3 600 ÷ 0.10 a day.
        let day: f64 = 50.0 * 3600.0 / 0.10;
        assert!((day - 1_800_000.0).abs() < 1e-6);
        assert!((30.0 * day - 54_000_000.0).abs() < 1e-3);
        assert!((0.01 * 30.0 * day - 540_000.0).abs() < 1e-3);
        // The page: (1 − objective) ÷ error ratio × window × burn rate.
        let fire: f64 = 0.01 / 1.0 * 60.0 * 14.4;
        assert!((fire - 8.64).abs() < 1e-9);
        assert!(right("page", "8.64"));
        assert!((0.01_f64 * 5.0 * 60.0 * 14.4 - 43.2).abs() < 1e-9);
        assert!((4.0_f64 / 3600.0 / 0.01 - 0.11).abs() < 0.005);
        assert!((4.0_f64 / 300.0 / 0.01 - 1.3).abs() < 0.05);
        // 2% of the month in an hour: 14.4 × 1 h ÷ 720 h.
        assert!((14.4_f64 / 720.0 - 0.02).abs() < 1e-12);
    }
}
