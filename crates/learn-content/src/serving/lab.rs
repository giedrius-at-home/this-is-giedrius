//! The lab: serve, batch, overload, measure.
//!
//! Its material is under `learn/labs/serving`: a small crate with no
//! dependencies, a toy model server whose "model" sleeps t0 + t1 × b ms for
//! a batch of b, with a dynamic batcher, a bounded queue, deadlines and an
//! injected stall, and a load generator with an open and a closed loop.
//! Part one was run on the course's 2-core ARM server with Rust 1.99.1, and
//! every output it quotes came from there. Part two serves a real model with
//! vLLM, which needs an Nvidia GPU that server does not have: it was written
//! from the documentation and source of vLLM v0.34.0 and run on the
//! learner's laptop `laptopone` (Ryzen 7 5700U, RTX 3050 Ti with 4 GB,
//! Ubuntu 26.04.1); every output it quotes came from there. The tests below
//! compute every number the questions rely on and check the ones the text
//! quotes.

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

/// `cargo test --release` in the lab's folder (the lines that matter).
const TEST_RUN: &str = "running 3 tests
test tests::a_batch_takes_the_oldest_and_drops_the_expired ... ok
test tests::a_request_is_read_to_its_body ... ok
test tests::percentiles_by_nearest_rank ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
...
running 1 test
test tests::the_schedule_has_the_rate_and_is_repeatable ... ok
...";

/// The server's first line, with the defaults.
const SERVER_LINE: &str = "toy-server on 127.0.0.1:41019: a batch of b takes 20 + 5 × b ms; max batch 1, max delay 0 ms, queue unbounded, deadline none; stops after 300 s";
/// One request with `curl -i`, then the metrics.
const CURL_ONE: &str = "HTTP/1.1 200 OK
Content-Type: text/plain
Content-Length: 33
Connection: close

generated in a batch of 1, 25 ms";
const TOY_METRICS: &str = "toy_served 1
toy_batches 1
toy_refused 0
toy_expired 0
toy_waiting 0";
/// The server's line for that second.
const SERVER_ONE: &str =
    "   1 s:   1 served in   1 batches (mean 1.0),   0 refused,   0 expired,   0 waiting";

/// Closed and open against a server that stalls 1 s every 5 s.
const CLOSED_STALL: &str = "closed loop, 2 users for 5 s: 160 sent; latency from the send
  160 ok (200), 0 refused (429), 0 expired (503), 0 failed
  200s, ms: p50 50.3  p90 51.1  p99 1050.3  max 1050.5
  second 0:  41 sent,  41 ok, p50    50.2 ms, max    52.4 ms
  second 1:  39 sent,  39 ok, p50    50.7 ms, max  1050.5 ms
  second 2:   1 sent,   1 ok, p50    50.3 ms, max    50.3 ms
  second 3:  39 sent,  39 ok, p50    50.2 ms, max    52.4 ms
  second 4:  40 sent,  40 ok, p50    50.3 ms, max    51.1 ms
  over 5.0 s to the last answer: throughput 31.8 ok a second; goodput 31.4 a second within 200 ms";
const OPEN_STALL: &str = "open loop, 30 a second (Poisson, seed 1) for 5 s: 155 sent, at most 2.8 ms behind schedule; latency from the intended send
  155 ok (200), 0 refused (429), 0 expired (503), 0 failed
  200s, ms: p50 528.5  p90 1026.8  p99 1074.7  max 1084.7
  second 0:  29 sent,  29 ok, p50    40.0 ms, max    69.2 ms
  second 1:  29 sent,  29 ok, p50    50.1 ms, max  1062.0 ms
  second 2:  38 sent,  38 ok, p50  1011.8 ms, max  1084.7 ms
  second 3:  26 sent,  26 ok, p50   822.7 ms, max   965.6 ms
  second 4:  33 sent,  33 ok, p50   518.8 ms, max   648.2 ms
  over 5.4 s to the last answer: throughput 28.6 ok a second; goodput 10.5 a second within 200 ms";

/// Batching off and on, at 10 and at 35 a second (the first three lines).
const BATCH_RUNS: [(&str, &str); 4] = [
    (
        "10 a second, batching off",
        "open loop, 10 a second (Poisson, seed 1) for 5 s: 48 sent, at most 0.1 ms behind schedule; latency from the intended send
  48 ok (200), 0 refused (429), 0 expired (503), 0 failed
  200s, ms: p50 26.0  p90 41.1  p99 48.0  max 48.0",
    ),
    (
        "10 a second, batching on",
        "open loop, 10 a second (Poisson, seed 1) for 5 s: 48 sent, at most 0.9 ms behind schedule; latency from the intended send
  48 ok (200), 0 refused (429), 0 expired (503), 0 failed
  200s, ms: p50 36.1  p90 41.4  p99 50.0  max 50.0",
    ),
    (
        "35 a second, batching off",
        "open loop, 35 a second (Poisson, seed 1) for 5 s: 189 sent, at most 1.9 ms behind schedule; latency from the intended send
  189 ok (200), 0 refused (429), 0 expired (503), 0 failed
  200s, ms: p50 84.4  p90 169.9  p99 206.9  max 223.8",
    ),
    (
        "35 a second, batching on",
        "open loop, 35 a second (Poisson, seed 1) for 5 s: 189 sent, at most 1.5 ms behind schedule; latency from the intended send
  189 ok (200), 0 refused (429), 0 expired (503), 0 failed
  200s, ms: p50 42.2  p90 58.0  p99 73.3  max 80.2",
    ),
];
/// The batching server's lines during the run at 35 a second.
const BATCH_SERVER: &str =
    "  17 s:  37 served in  24 batches (mean 1.5),   0 refused,   0 expired,   0 waiting
  18 s:  43 served in  26 batches (mean 1.7),   0 refused,   0 expired,   0 waiting
  19 s:  30 served in  18 batches (mean 1.7),   0 refused,   0 expired,   2 waiting";

/// Overload, 60 a second against 40 a second of capacity.
const UNBOUNDED_RUN: &str = "open loop, 60 a second (Poisson, seed 1) for 5 s: 324 sent, at most 2.1 ms behind schedule; latency from the intended send
  324 ok (200), 0 refused (429), 0 expired (503), 0 failed
  200s, ms: p50 1509.2  p90 2880.6  p99 3156.1  max 3186.9
  second 0:  58 sent,  58 ok, p50   249.7 ms, max   527.7 ms
  second 1:  64 sent,  64 ok, p50   905.6 ms, max  1135.4 ms
  second 2:  77 sent,  77 ok, p50  1496.0 ms, max  2042.7 ms
  second 3:  66 sent,  66 ok, p50  2427.2 ms, max  2736.5 ms
  second 4:  59 sent,  59 ok, p50  2912.6 ms, max  3186.9 ms
  over 8.2 s to the last answer: throughput 39.6 ok a second; goodput 2.9 a second within 200 ms";
const UNBOUNDED_SERVER: &str =
    "   1 s:  18 served in  18 batches (mean 1.0),   0 refused,   0 expired,   6 waiting
   2 s:  40 served in  40 batches (mean 1.0),   0 refused,   0 expired,  36 waiting
   3 s:  39 served in  39 batches (mean 1.0),   0 refused,   0 expired,  57 waiting
   4 s:  40 served in  40 batches (mean 1.0),   0 refused,   0 expired,  95 waiting
   5 s:  39 served in  39 batches (mean 1.0),   0 refused,   0 expired, 112 waiting
   6 s:  40 served in  40 batches (mean 1.0),   0 refused,   0 expired, 107 waiting
   7 s:  40 served in  40 batches (mean 1.0),   0 refused,   0 expired,  67 waiting
   8 s:  40 served in  40 batches (mean 1.0),   0 refused,   0 expired,  27 waiting
   9 s:  28 served in  28 batches (mean 1.0),   0 refused,   0 expired,   0 waiting";
const BOUNDED_RUN: &str = "open loop, 60 a second (Poisson, seed 1) for 5 s: 324 sent, at most 2.5 ms behind schedule; latency from the intended send
  204 ok (200), 113 refused (429), 7 expired (503), 0 failed
  200s, ms: p50 146.0  p90 172.1  p99 175.7  max 176.6
  second 0:  58 sent,  44 ok, p50   128.6 ms, max   175.4 ms
  second 1:  64 sent,  40 ok, p50   145.6 ms, max   175.7 ms
  second 2:  77 sent,  40 ok, p50   157.8 ms, max   176.6 ms
  second 3:  66 sent,  39 ok, p50   147.9 ms, max   174.0 ms
  second 4:  59 sent,  41 ok, p50   140.7 ms, max   175.2 ms
  over 5.2 s to the last answer: throughput 39.5 ok a second; goodput 39.5 a second within 200 ms";

/// The rate sweep's CSV.
const KNEE_CSV: &str = "mode,load,sent,ok,refused,expired,p50_ms,p99_ms,throughput,goodput
open,20,86,86,0,0,33.5,50.9,21.5,21.5
open,40,167,167,0,0,42.4,67.4,41.8,41.8
open,60,265,265,0,0,51.4,90.2,65.6,65.6
open,80,343,343,0,0,59.7,111.3,85.2,85.2
open,100,419,419,0,0,71.9,134.1,103.7,103.7
open,120,499,499,0,0,101.6,222.5,121.3,117.2
open,140,592,592,0,0,357.9,560.7,130.7,32.4
open,160,671,671,0,0,663.5,1164.5,130.9,14.6";
const KNEE_SERVER: &str =
    "  27 s: 136 served in  17 batches (mean 8.0),   0 refused,   0 expired,  40 waiting
  28 s: 128 served in  16 batches (mean 8.0),   0 refused,   0 expired,  45 waiting";

/// The versions on laptopone, as `uv pip install` and the driver reported them.
const LAPTOP: &str = "vllm==0.34.0, torch==2.14.0+cu132, driver 595.112.07";

/// The first start's log, the lines that matter (cut at the left).
const COLD_LOG: &str = "[weight_utils.py:567] Time spent downloading weights for HuggingFaceTB/SmolLM2-360M-Instruct: 1274.463292 seconds
[default_loader.py:543] Loading weights took 0.19 seconds
[model_runner.py:441] Model loading took 0.68 GiB memory and 1277.778761 seconds
[monitor.py:62] [backbone] torch.compile took 13.65 s in total
[gpu_worker.py:795] Available KV cache memory: 2.73 GiB
[model_runner.py:1216] Graph capturing finished in 6 secs, took 0.45 GiB
[extensible_kv_cache.py:693] Memory after warmup: 2.24 GiB free, 0.06 GiB committed to the KV cache, 0.17 GiB kept for transient activations (0.17 GiB allocated at peak, 0.14 GiB of torch reservation growth); 460 KV cache blocks (1.12 GiB) fit within the requested 3.68 GiB. Torch may reserve up to 1.52 GiB.
[kv_cache_utils.py:1168] GPU KV cache size: 29,440 tokens, Maximum concurrency for 8,192 tokens per request: 3.59x
[core.py:451] init engine (profile, create kv cache, warmup model) took 32.43 s (compilation: 13.65 s)";

/// One question by `curl -i` to the chat endpoint.
const VLLM_CURL: &str = r#"HTTP/1.1 200 OK
date: Thu, 10 Dec 2026 04:33:02 GMT
server: uvicorn
content-length: 988
content-type: application/json
vary: Origin

{"id":"chatcmpl-805bdbc183d55cd5","object":"chat.completion","created":1796877183,"model":"HuggingFaceTB/SmolLM2-360M-Instruct","choices":[{"index":0,"message":{"role":"assistant","content":"In this case, there is no specific way to post synthetic instruction that would ask you to \"renew\" your parking permit. Since the instruction lacks clear guidance, I'd recommend to simply wait for a response. It's possible that there is a specific employee involved in the process who could assist you,", ...},"finish_reason":"length", ...}], ...,"usage":{"prompt_tokens":38,"total_tokens":98,"completion_tokens":60, ...}, ...}"#;

/// The metrics after that question (two requests: the start script's and it).
const VLLM_METRICS: &str = r#"vllm:num_requests_running{engine="0",model_name="HuggingFaceTB/SmolLM2-360M-Instruct"} 0.0
vllm:num_requests_waiting{engine="0",model_name="HuggingFaceTB/SmolLM2-360M-Instruct"} 0.0
vllm:kv_cache_usage_perc{engine="0",model_name="HuggingFaceTB/SmolLM2-360M-Instruct"} 0.0
vllm:time_to_first_token_seconds_count{engine="0",model_name="HuggingFaceTB/SmolLM2-360M-Instruct"} 2.0
vllm:time_to_first_token_seconds_sum{engine="0",model_name="HuggingFaceTB/SmolLM2-360M-Instruct"} 0.033879995346069336
vllm:request_queue_time_seconds_count{engine="0",model_name="HuggingFaceTB/SmolLM2-360M-Instruct"} 2.0"#;

/// `vllm bench serve`, 200 prompts of 400 tokens in and 250 out, by rate:
/// (rate, request throughput, goodput, output tokens/s, peak concurrent,
/// TTFT p50, TTFT p99, ITL p50, ITL p99), as the benchmark printed them.
type SweepRow = (&'static str, f64, f64, f64, u32, f64, f64, f64, f64);
const SWEEP: [SweepRow; 4] = [
    ("4", 3.88, 3.88, 970.88, 22, 55.90, 116.84, 6.65, 37.47),
    ("8", 7.36, 7.36, 1839.55, 50, 86.80, 200.40, 10.81, 64.18),
    (
        "16", 8.52, 2.43, 2129.87, 138, 3124.31, 8454.90, 13.26, 131.11,
    ),
    (
        "inf", 9.25, 1.48, 2312.80, 200, 7137.07, 18649.48, 13.06, 146.64,
    ),
];

/// The run at rate 8 as printed (the lines that matter).
const RATE8: &str = "============ Serving Benchmark Result ============
Successful requests:                     200
Failed requests:                         0
Request rate configured (RPS):           8.00
Benchmark duration (s):                  27.18
Request throughput (req/s):              7.36
Request goodput (req/s):                 7.36
Output token throughput (tok/s):         1839.55
Peak concurrent requests:                50.00
---------------Time to First Token----------------
P50 TTFT (ms):                           86.80
P99 TTFT (ms):                           200.40
---------------Inter-token Latency----------------
P50 ITL (ms):                            10.81
P99 ITL (ms):                            64.18
----------------End-to-end Latency----------------
P50 E2EL (ms):                           3837.87
P99 E2EL (ms):                           4617.98
==================================================";

/// One a second, 60 prompts: the default slots against one slot
/// (request throughput, TTFT p50, TTFT p99, ITL p50, ITL p99, E2EL p50).
const SLOTS: [(&str, f64, f64, f64, f64, f64, f64); 2] = [
    ("default", 0.98, 47.61, 71.53, 5.91, 7.62, 1540.30),
    (
        "--max-num-seqs 1",
        0.69,
        13153.57,
        25577.57,
        5.64,
        6.44,
        14544.29,
    ),
];

/// The prefix-cache counters before and after the shared-prefix run.
const PREFIX_BEFORE: (f64, f64) = (344_040.0, 0.0);
const PREFIX_AFTER: (f64, f64) = (484_040.0, 114_624.0);
const PREFIX_RUN: &str = "Successful requests:                     200
Total input tokens:                      140000
Request throughput (req/s):              3.95
P50 TTFT (ms):                           31.55
P99 TTFT (ms):                           60.09
P50 ITL (ms):                            6.30
P99 ITL (ms):                            14.10";

/// The warm start, timed to the first answer, and its log.
const WARM: &str = "42.9 s to the first answer";
const WARM_LOG: &str = "[default_loader.py:543] Loading weights took 0.27 seconds
[monitor.py:62] [backbone] torch.compile took 0.18 s in total
[model_runner.py:1216] Graph capturing finished in 6 secs, took 0.45 GiB
[core.py:451] init engine (profile, create kv cache, warmup model) took 17.14 s (compilation: 0.18 s)";

/// A request refused while the bounded server was overloaded.
const REFUSED: &str = r#"HTTP/1.1 503 Service Unavailable
date: Thu, 10 Dec 2026 04:44:19 GMT
server: uvicorn
content-length: 188
content-type: application/json
vary: Origin

{"error":{"message":"The engine is currently busy and cannot accept new requests. Please try again later or on a different instance.","type":"Service Unavailable","param":null,"code":503}}"#;

/// The overload run against the bounded server (the lines that matter).
const BOUND_RUN: &str = "Successful requests:                     56
Failed requests:                         244
Request throughput (req/s):              4.42
Request goodput (req/s):                 0.71
Peak concurrent requests:                24.00
P50 TTFT (ms):                           1721.84
P99 TTFT (ms):                           1932.69
P50 E2EL (ms):                           3466.79
P99 E2EL (ms):                           3742.34";

/// The rate sweep as a table.
fn sweep_table() -> String {
    let mut out = String::from(
        "rate  req/s  goodput  out tok/s  peak  TTFT p50  TTFT p99  ITL p50  ITL p99\n",
    );
    for (rate, thr, good, tok, peak, t50, t99, i50, i99) in SWEEP {
        out += &format!(
            "{rate:>4}  {thr:>5.2}  {good:>7.2}  {tok:>9.0}  {peak:>4}  {t50:>8.0}  {t99:>8.0}  {i50:>7.1}  {i99:>7.1}\n"
        );
    }
    out.push_str("(times in ms)");
    out
}

/// The two slot settings as a table.
fn slots_table() -> String {
    let mut out =
        String::from("server            req/s  TTFT p50  TTFT p99  ITL p50  ITL p99  E2EL p50\n");
    for (name, thr, t50, t99, i50, i99, e50) in SLOTS {
        out += &format!(
            "{name:<16}  {thr:>5.2}  {t50:>8.0}  {t99:>8.0}  {i50:>7.2}  {i99:>7.2}  {e50:>8.0}\n"
        );
    }
    out.push_str("(times in ms)");
    out
}

fn lab() -> Lesson {
    let sweep = sweep_table();
    let slots = slots_table();
    Lesson::new("serving", "lab", "Serve, batch, overload, measure", 90)
        .lab()
        .summary("Serve a toy model and load it with an open and a closed loop, see coordinated omission, find where batching wins and loses, bound a queue for a latency objective and count the refusals, sweep the rate to the knee, and then do the same to a real model with vLLM on a laptop GPU: its cache, its knee, one slot against many, the prefix cache, its refusals and its cold start.")
        .text(
            "This lab is the course at a terminal, in two parts.

Part one uses the lab's own programs, a small Rust crate with no dependencies: a toy model server whose \"model\" sleeps t0 + t1 × b milliseconds for a batch of b, with a dynamic batcher, a queue that may be bounded, deadlines and a stall you can inject, and a load generator with an open and a closed loop. You send one request with `curl`, watch a closed loop hide a stall that an open loop sees, find the load at which batching loses and the one at which it wins, overload a server with and without a bound on its queue, and sweep the rate to the knee. **Every output shown in part one came from running it on the course's 2-core ARM server**, with Rust 1.99.1, while other sessions were using the same two cores: its milliseconds are about, its counts are not. Your times will differ a little, and no question asks for them.

Part two does the same to a real model. It needs Linux and an Nvidia GPU of compute capability 7.5 or newer, so it is for `laptopone` and its RTX 3050 Ti with 4 GB, not for `laptoptwo` or the Mac. You install vLLM, serve `HuggingFaceTB/SmolLM2-360M-Instruct` (360 million parameters, Apache 2.0), read the size of its key-value cache from its start-up log, ask it one question with `curl`, find its knee with `vllm bench serve`, give it one slot instead of many, watch its prefix cache count hits, make it refuse, and time its cold start. **Every output shown in part two came from there**: laptopone, Ubuntu 26.04.1, Nvidia driver 595.112.07, vLLM 0.34.0 with PyTorch 2.14.0 for CUDA 13.2, installed with `uv` 0.13.13. Where the laptop did something other than what the course's lessons led you to expect, the step says so.",
        )
        .task(&format!(
            r#"**Get the lab, build it, serve one request.** From the root of the repository, copy the lab out, so that what you change is yours:

```bash
cp -r learn/labs/serving ~/serving-lab
```

```bash
cd ~/serving-lab
```

Read `README.md`, then `src/lib.rs`: one HTTP/1.1 request on each connection, `take_batch`, the batcher's rule (the oldest requests first, up to the maximum batch, and any that waited past their deadline set apart so that they never reach the model), and the percentile by nearest rank. Then `src/bin/toy-server.rs`: one thread is the batcher and the model, and every connection has a thread of its own that queues its request and waits for the answer on a channel. The "model" is `thread::sleep(t0 + t1 × b)`, the cost model of *Batching: static, dynamic, continuous*, with its t0 = 20 ms and t1 = 5 ms. Then:

```bash
cargo test --release
```

```
{TEST_RUN}
```

Start the server in one terminal. It listens on 127.0.0.1, on a port the system chooses, and says which on its first line:

```bash
cargo run -q --release --bin toy-server
```

```
{SERVER_LINE}
```

In a second terminal, in the same folder, put that address in a variable (yours has another port), and send one request with `curl`, `-i` to see the status line and the headers:

```bash
ADDR=127.0.0.1:41019
```

```bash
curl -s -i -X POST http://$ADDR/generate -d 'Hallo'
```

```
{CURL_ONE}
```

```bash
curl -s http://$ADDR/metrics
```

```
{TOY_METRICS}
```

and the server printed, for that second:

```
{SERVER_ONE}
```

A batch of one took 20 + 5 = 25 ms, and that is all this server can do with batching off: 1 000 ÷ 25 = 40 requests a second. Leave it running (it stops by itself after 300 s; start it again when it has). Everything here ran on the course's server, on two shared cores; your milliseconds will differ a little, your counts not."#
        ))
        .choice(
            "slow",
            "Predict before the next task. The server is started with `--stall-every 5 --stall 1000`: about once in five seconds one batch takes 1 s longer. Two 5-second runs meet one stall each: `loadgen closed` with 2 users, each sending its next request as soon as its answer is back, timed from the send; and `loadgen open` at 30 a second, sent on schedule and timed from the intended send. How many requests does each record as slower than 200 ms?",
            &[
                "The closed loop about 2, one for each user; the open loop about 30 or more: every request due during the stall, and those queued behind them while the backlog drains.",
                "Both about 30: a second of stall at about 30 requests a second hits the same requests whoever sends them.",
                "The closed loop more: its users send faster than 30 a second, so more of their requests meet the stall.",
                "Both 1: one batch was slow, and a batch here holds one request.",
            ],
            0,
            "A closed-loop user waits for its answer before it sends again, so during the stall each of the two users has one request in the server and sends nothing else: the generator stops asking exactly while the server cannot answer, and records 2 slow requests for a stall that a real crowd would have filled. That is coordinated omission, the subject of *Load testing and capacity planning*. The open loop keeps sending on its schedule: about 30 requests arrive during the second of stall, and they then wait for each other, with only 40 − 30 = 10 a second of spare capacity to drain them, so requests due after the stall are late too.",
        )
        .task(&format!(
            r#"**Two loops against a stall.** Read `src/bin/loadgen.rs`: `open` draws a schedule of Poisson arrivals from a seed, sleeps to each time, starts a short thread for the request, and times it from `at`, the moment it should have gone; `closed` gives each user a loop of send, wait, record, with the clock started at the send. Stop the server (Ctrl-C) and start it with the stall:

```bash
cargo run -q --release --bin toy-server -- --stall-every 5 --stall 1000
```

and, after updating `ADDR`, the two loops one after the other:

```bash
timeout 30 cargo run -q --release --bin loadgen -- closed $ADDR 2 5
```

```
{CLOSED_STALL}
```

```bash
timeout 30 cargo run -q --release --bin loadgen -- open $ADDR 30 5
```

```
{OPEN_STALL}
```

(`timeout 30` is a second guard; `loadgen` also gives up on any answer after 10 s. On a Mac without `timeout`, leave it out.) The server owes no stall for time it spent idle: after a second with nothing to do its clock starts again, with the next stall half a period away, so each of these runs meets one stall, however long you took to type the command. The closed loop kept the server busy at 2 × 25 = 50 ms a request, recorded its two slow answers and nothing else: from the goodput, (31.8 − 31.4) × 5.0 ≈ 2 requests over 200 ms. Its p99 shows the stall only because 2 of 160 is just over 1%: the p99 is the 159th of the 160, the second slowest. The open loop's slow requests are all those due from the stall onwards, (28.6 − 10.5) × 5.4 ≈ 98 of them, and its p90 is 1 027 ms: the backlog of the stalled second drains at only 10 a second, so it lasted to the end of the run. It sent every request within 2.8 ms of its schedule, so it measured the server, not itself. Both runs met one stall of the same second; only one of them reports what thirty residents would have felt.

One more thing the closed loop hides: it was **past the knee**. Two users with no pause keep a one-at-a-time server busy all the time, at its 40 a second, and still saw a p50 of 50 ms, because a closed loop can never have more than its users waiting. An open loop past the knee has no such limit, as the overload task will show."#
        ))
        .multi(
            "loses",
            "Predict before the next task. Two servers: one with batching off (`--max-batch 1`), one with `--max-batch 8 --max-delay 10`, which holds a lone request up to 10 ms for company. Each gets an open load at 10 a second, then at 35. Tick every true statement.",
            &[
                "At 10 a second, batching on has the higher p50: most requests arrive alone and wait the full 10 ms for nobody.",
                "At 10 a second, batching on has the lower p50, since every batch is cheaper per request.",
                "At 35 a second, batching off has the higher p99: it runs at 35 ÷ 40 of its capacity, and the queue that Poisson arrivals build at that load is long.",
                "At 35 a second, both have about the same p99, since both keep up with the load.",
            ],
            &[0, 2],
            "At 10 a second, a request finds another within 10 ms only about one time in ten, so it usually waits the whole delay and then runs alone: 10 + 25 = 35 ms against 25. A batch saves time only when there is someone to share it with.

At 35 a second the server with batching off is at utilisation 35 × 25 ms = 0.875, and *Latency, throughput and the percentiles that matter* showed what waits do near 1: they grow as ρ ÷ (1 − ρ). The batching server's capacity is far above the load (a batch of 8 takes 60 ms: 133 a second), so its utilisation is low and its queue short; the 10 ms delay is now usually cut short, because a batch fills or the worker comes free with several requests waiting. Both keep up on average, which says nothing about their tails.",
        )
        .task(&format!(
            r#"**Batching off and on, at a low and a high rate.** Stop the server, and start two, one in each of two terminals:

```bash
cargo run -q --release --bin toy-server -- --max-batch 1
```

```bash
cargo run -q --release --bin toy-server -- --max-batch 8 --max-delay 10
```

Put their addresses in `OFF` and `ON` (`OFF=127.0.0.1:...`, as before), and in a third terminal send each the same two loads, the same schedule each time since the seed is the same:

```bash
for r in 10 35; do for a in $OFF $ON; do timeout 30 cargo run -q --release --bin loadgen -- open $a $r 5; done; done
```

The first three lines of each, in that order:

```
{}
```

```
{}
```

```
{}
```

```
{}
```

and the batching server's lines while the load was 35 a second:

```
{BATCH_SERVER}
```

At 10 a second, batching cost every request its 10 ms of delay (p50 36 ms against 26); at 35 it halved the p50 and took the p99 from 207 ms to 73. The server's own lines say why: at 35 a second its batches held 1.5 to 1.7 requests on average, never near 8, and that was enough. A batch of 2 takes 30 ms instead of the 50 that two batches of 1 take, so the capacity rose exactly where the queue was building. The rule from *Batching: static, dynamic, continuous* in two runs: the delay is a price paid at low load for a capacity used at high load."#,
            BATCH_RUNS[0].1, BATCH_RUNS[1].1, BATCH_RUNS[2].1, BATCH_RUNS[3].1
        ))
        .number(
            "bound",
            "Predict before the next task. The server runs one request at a time, 25 ms each. The objective is that every request it serves is answered within 200 ms of arriving. With `--queue B`, a request is refused when B requests are already waiting. What is the largest B for which a request that is admitted always meets the objective?",
            7.0,
            "requests",
            "An admitted request finds at most B − 1 others waiting, and one in service with up to 25 ms left. It waits at most (B − 1) × 25 + 25 = 25B ms, and then takes its own 25 ms: 25 × (B + 1) ms in all. 25 × (B + 1) ≤ 200 gives B ≤ 7.

The task runs B = 6, so the worst case is 25 × 7 = 175 ms; you will see a maximum of 176.6 ms, the arithmetic plus the operating system. A queue's bound is a latency bound in disguise: bound = objective ÷ service time − 1, here. The task also gives that server a deadline of 150 ms, and with this bound it is too tight: an admitted request waits at most 6 × 25 = 150 ms and is answered by 175 ms, inside the 200 ms objective, so every request the deadline drops would have been answered in time. In the run it cost 7 answers. A deadline consistent with the objective is the objective less the request's own service time, 200 − 25 = 175 ms; then it drops only what a stall, which no bound foresees, has made late.",
        )
        .hint("In the worst case, how many requests are ahead of an admitted request, and how long can each of them take?")
        .task(&format!(
            r#"**Overload, with and without a bound.** Two servers again, both with batching off, so 40 a second at most: one with an unbounded queue, the default, and one that refuses with 429 when 6 are waiting and drops, with 503, any request that waited more than 150 ms before reaching the model:

```bash
cargo run -q --release --bin toy-server
```

```bash
cargo run -q --release --bin toy-server -- --queue 6 --deadline 150
```

Put their addresses in `FREE` and `BOUND`. Then 60 a second for 5 s at each, half as much again as either can serve:

```bash
timeout 30 cargo run -q --release --bin loadgen -- open $FREE 60 5
```

```
{UNBOUNDED_RUN}
```

and the unbounded server's lines meanwhile:

```
{UNBOUNDED_SERVER}
```

Every request was served, and almost none in time. The queue grew by about 20 a second, as 60 − 40 says, to 112 at the end of the schedule; each second's p50 was about 600 ms worse than the last's; the server worked at its full 40 a second for 8 s; and the goodput was 2.9 a second. Then the bounded one:

```bash
timeout 30 cargo run -q --release --bin loadgen -- open $BOUND 60 5
```

```
{BOUNDED_RUN}
```

Throughput is the same 40 a second, the most the model can do; goodput went from 2.9 to 39.5, because each refusal took a second's waiting off everyone behind it. 113 requests were told at once, with `Retry-After: 1`, to come back, and 7 that the bound let in had waited just past 150 ms, the edge of what a bound of 6 allows (6 × 25 ms), and were dropped by the deadline. Those 7 would have been answered by about 175 ms, in time: the deadline of 150 ms is tighter than the objective needs, and a deadline of 175 ms would have kept them. Check the server's lines: `waiting` never went over 6."#
        ))
        .about(
            "ceiling",
            "Predict before the next task. A server batches with `--max-batch 8` and t0 = 20 ms, t1 = 5 ms. However high the load, how many requests a second can it serve at most?",
            133.3,
            1.0,
            "a second",
            "At high load every batch is full: 8 requests in 20 + 5 × 8 = 60 ms, so 8 ÷ 0.060 = 133.3 a second. Nothing above that rate is served; the rest waits.

That is the ceiling. The knee comes before it: the p99 climbs as the load nears the ceiling, so the highest rate that meets a latency objective is below 133, by how much depends on the objective and the arrivals.",
        )
        .task(&format!(
            r#"**The knee.** One batching server, the delay cut to 5 ms:

```bash
cargo run -q --release --bin toy-server -- --max-batch 8 --max-delay 5
```

Put its address in `ADDR`, as before (it has a new port). `loadgen` appends its row to the file `--csv` names, so remove any `knee.csv` of an earlier try first:

```bash
rm -f knee.csv
```

Then a sweep of rates, 4 s each, every run adding a row to `knee.csv`:

```bash
for r in 20 40 60 80 100 120 140 160; do timeout 30 cargo run -q --release --bin loadgen -- open $ADDR $r 4 --csv knee.csv > /dev/null; done
```

```bash
cat knee.csv
```

```
{KNEE_CSV}
```

The server's lines during the last runs:

```
{KNEE_SERVER}
```

Read it as a curve: throughput rises with the load up to 120 and then stops at 131, the ceiling you computed less the operating system's share; the batches are full (mean 8.0) and the queue grows. The p99 grows slowly to 134 ms at 100 a second, then jumps. With an objective of p99 ≤ 200 ms, this server's capacity is **100 a second**, three quarters of its ceiling; at 120 it misses by 22 ms, and the goodput, which counts each request against 200 ms, has started to fall. Past the knee the goodput collapses (32 at 140, 15 at 160) while the throughput stays at the ceiling: a server that is "doing 131 a second" and serving almost nobody in time. Plot the two columns if you like; *Load testing and capacity planning* turns this rate into a number of replicas."#
        ))
        .task(&format!(
            r#"**Install vLLM on laptopone.** Part two runs on `laptopone`; ssh to it and keep two terminals open there. vLLM's quickstart installs it with `uv`, in a virtual environment of its own. If `uv --version` finds nothing, install `uv` first as its documentation says (`curl -LsSf https://astral.sh/uv/install.sh | sh`, then open a new shell). Mind the disk before you start: with `vllm download-kernels` the virtual environment ended at 19 GB on laptopone (about 10 GB of it fetched by `download-kernels`), and the model, the compile cache and pip's cache come on top, so have about 25 GB free (`df -h ~`). Then, in a folder of its own:

```bash
mkdir -p ~/vllm-lab
```

```bash
cd ~/vllm-lab
```

```bash
uv venv --python 3.12 --seed
```

```bash
source .venv/bin/activate
```

```bash
uv pip install vllm==0.34.0 --torch-backend=auto
```

```bash
vllm download-kernels
```

`--torch-backend=auto` lets `uv` pick the PyTorch build for the CUDA of your driver; the last lines of the install name what it chose. On laptopone they were, with the driver from `nvidia-smi`:

```
{LAPTOP}
```

Pin the release, as above: every flag and log line in this part is vLLM 0.34.0's. Mind the size. Over a weak Wi-Fi link the install took about an hour and a half and `download-kernels` another hour (it fetched FlashInfer's precompiled kernels for every GPU generation: about 10 GB of the virtual environment, which ended at 19 GB, and about 3 GB more left in pip's cache, `~/.cache/pip`). Leave out `download-kernels` if the disk is short: vLLM then compiles what it needs when it first needs it. Every terminal you use below starts with `cd ~/vllm-lab` and `source .venv/bin/activate`."#
        ))
        .task(&format!(
            r#"**Start it, cold, and ask it one question.** In the first terminal, with the time written down first, so you can measure the cold start:

```bash
date
```

```bash
vllm serve HuggingFaceTB/SmolLM2-360M-Instruct 2>&1 | tee cold.log
```

The first start downloads the model from Hugging Face, compiles it with `torch.compile`, captures CUDA graphs and sizes the key-value cache. Wait for `Application startup complete.` On laptopone the lines that matter were (cut at the left):

```
{COLD_LOG}
```

Then, in the second terminal, one question to the OpenAI-compatible endpoint:

```bash
curl -s -i localhost:8000/v1/chat/completions -H 'Content-Type: application/json' -d '{{"model": "HuggingFaceTB/SmolLM2-360M-Instruct", "messages": [{{"role": "user", "content": "How do I renew my parking permit?"}}], "max_tokens": 60}}'
```

```
{VLLM_CURL}
```

(shortened where it says `...`), and the metrics, the gauges and the time to first token, by the names of *Latency, throughput and the percentiles that matter*:

```bash
curl -s localhost:8000/metrics | grep -E '^vllm:(num_requests_(running|waiting)\{{|kv_cache_usage_perc|time_to_first_token_seconds_(count|sum)|request_queue_time_seconds_count)'
```

```
{VLLM_METRICS}
```

On laptopone the count was two requests, because a helper script that started the server there sent a readiness request of one token first; you sent none, so yours will say 1. The mean time to first token was 17 ms with nobody else asking. The answer is fluent and useless: a model of 360 million parameters stands in for the help desk's model as a load, not as an advisor, and `finish_reason` says it stopped at the 60 tokens it was allowed.

Read the log by stages. The cold start took **22 minutes**: 1 274 s of it downloading 690 MB of weights over the Wi-Fi, 13.65 s compiling, 6 s capturing graphs, and the rest under a minute. On a laptop at home the network was the cold start, as *Autoscaling and cold starts* warned that it can be. The key-value cache: the engine found 2.73 GiB it could give it, but committed **460 blocks of 64 tokens, 1.12 GiB**, and reported 29,440 tokens and a concurrency of 3.59 for a request of the full 8 192. That is less than the 2.3 GiB the figure of *The key-value cache in text generation* guessed, and this release says why in its own words: its cache is "extensible", grown in blocks within the memory it was given: the blocks "fit within the requested 3.68 GiB", where the lesson's figure set 1 GiB apart for everything else. Your numbers may differ; read yours."#
        ))
        .about(
            "cache",
            "The start-up log said: GPU KV cache size: 29,440 tokens. SmolLM2-360M has 32 layers, 5 key-value heads of dimension 64, and its cache is kept in 16-bit numbers. How many GiB is that cache?",
            1.12,
            0.02,
            "GiB",
            "A token's keys and values take 2 (a key and a value) × 32 layers × 5 heads × 64 × 2 bytes = 40 960 bytes. 29 440 × 40 960 = 1 205 862 400 bytes, and ÷ 1 073 741 824 that is 1.12 GiB: exactly the 460 blocks × 64 tokens of the line above it.

The concurrency is the same sum turned round: 29 440 ÷ 8 192 = 3.59 requests at the model's full context, which is why it says x. Requests of 650 tokens, as below, fit about 45 at once; more than that and the scheduler has to wait or preempt.",
        )
        .task(&format!(
            r#"**Find the knee.** Leave the server running. In the second terminal, the open load of *Load testing and capacity planning*: 200 prompts of 400 random tokens, answers of exactly 250 (`--ignore-eos`), at four rates, `inf` meaning all at once, with a goodput objective of a first token within 1 s and 50 ms a token after it:

```bash
for r in 4 8 16 inf; do timeout 900 vllm bench serve --model HuggingFaceTB/SmolLM2-360M-Instruct \
  --dataset-name random --random-input-len 400 --random-output-len 250 --ignore-eos --seed 1 \
  --num-prompts 200 --request-rate $r --percentile-metrics ttft,itl,e2el --metric-percentiles 50,99 \
  --goodput ttft:1000 tpot:50 > rate$r.txt; done
```

Each run prints a block like this one, the rate of 8 (shortened):

```bash
cat rate8.txt
```

```
{RATE8}
```

The four, side by side:

```
{sweep}
```

Read it as the toy server's knee in part one. Up to 8 a second the throughput follows the load, the goodput equals it, and the p99 time to first token is 0.2 s. At 16 the throughput stops at 8.5, the TTFT p50 jumps to 3 s, and the goodput falls to 2.4: the requests are served, late. All at once, the ceiling is about 9.3 a second, 2 300 output tokens a second, and the counter `vllm:num_preemptions` stood at 151 after these runs on laptopone (read yours after the last run with `curl -s localhost:8000/metrics | grep '^vllm:num_preemptions'`; on the page it has `_total` after its name): 200 requests at once want far more than the 45 the cache holds. The capacity of this laptop for the objective is between 8 and 9 requests a second, close to the ceiling, because continuous batching keeps adding answers to the running batch: ITL p50 doubled from 6.7 to 13 ms as the batch filled, which is the price, and well inside 50 ms."#
        ))
        .choice(
            "slot",
            "Predict before the next task. With the default slots, at 1 request a second, an answer of 250 tokens took 1.54 s from send to last token (p50), and its first token came after 48 ms. The server is restarted with `--max-num-seqs 1`, one answer at a time, and given the same load. What happens?",
            &[
                "The time to first token grows to many seconds and keeps growing, and the time between tokens hardly changes: one slot serves at most 1 ÷ 1.54 = 0.65 answers a second, less than the 1 that arrive, so a queue builds in front of a fast slot.",
                "Little changes: 1 request a second is a light load for this GPU, which managed 9 a second in the last task.",
                "The time between tokens grows a lot, since one sequence at a time uses the GPU badly, and the time to first token stays short.",
                "The server refuses the requests it cannot run, with 503.",
            ],
            0,
            "The slot, not the GPU, is the limit now. An answer holds its slot for its whole length, about 1.5 s, so the slot serves 0.65 a second whatever the GPU could do beside it; at 1 a second the utilisation is above 1 and the queue grows without end for as long as the load lasts. Every answer, once started, runs alone in its batch, so its own tokens come as fast as ever, a little faster in fact. Nothing is refused: without `--max-num-queued-reqs` vLLM's queue is unbounded, as *Queues, admission and backpressure* said.",
        )
        .task(&format!(
            r#"**One slot against many.** In the first terminal stop the server (Ctrl-C) and start it again with one slot:

```bash
vllm serve HuggingFaceTB/SmolLM2-360M-Instruct --max-num-seqs 1
```

In the second, 60 prompts at 1 a second against this server, into `slot1.txt`:

```bash
timeout 900 vllm bench serve --model HuggingFaceTB/SmolLM2-360M-Instruct \
  --dataset-name random --random-input-len 400 --random-output-len 250 --ignore-eos --seed 1 \
  --num-prompts 60 --request-rate 1 --percentile-metrics ttft,itl,e2el --metric-percentiles 50,99 > slot1.txt
```

Then stop the server, start it again without the flag (`vllm serve HuggingFaceTB/SmolLM2-360M-Instruct`), and send the same load to the default, into `slots-default.txt`:

```bash
timeout 900 vllm bench serve --model HuggingFaceTB/SmolLM2-360M-Instruct \
  --dataset-name random --random-input-len 400 --random-output-len 250 --ignore-eos --seed 1 \
  --num-prompts 60 --request-rate 1 --percentile-metrics ttft,itl,e2el --metric-percentiles 50,99 > slots-default.txt
```

On laptopone:

```
{slots}
```

One slot took the TTFT p50 from 48 ms to 13 s and the throughput from the 1 a second that arrived to the 0.69 it could serve; the statistics line the server writes to its terminal at intervals (`Running: … reqs, Waiting: … reqs`) showed up to 17 waiting during the one-slot run on laptopone. The ITL went down, from 5.9 ms to 5.6, since each step carried one sequence. A slot holds a request for the whole answer, so `--max-num-seqs` is a bound on concurrency, and with too few slots the queue in front of them is where the time goes: *Batching: static, dynamic, continuous* in one run.

One more thing the logs show. With one slot the engine reported a larger cache, 42,560 tokens against 29,440: it captured fewer CUDA graphs, for batches of at most 1, and kept the memory for the cache. The size of the cache is decided at start-up from everything else the engine keeps."#
        ))
        .about(
            "hits",
            "Predict before the next task. Each of 200 requests is a shared prefix of 600 tokens and then 100 tokens of its own, sent one after another to a server with prefix caching on and blocks of 64 tokens. vLLM counts in tokens: `prefix_cache_queries` the prompt tokens looked up, `prefix_cache_hits` those found. What share of the queried tokens are hits, in percent?",
            81.9,
            1.5,
            "percent",
            "A block is found only if it and every block before it hold the same tokens. The prefix fills 600 ÷ 64 = 9 whole blocks, 576 tokens; the tenth block holds 24 tokens of the prefix and 40 of the request's own, so it never matches. The first request finds nothing and fills the cache; the other 199 each find 576 tokens. 199 × 576 = 114 624 hits out of 200 × 700 = 140 000 queried: 81.9%.

Not 600 ÷ 700 = 85.7%: a part block is never shared, and the first request always pays in full.",
        )
        .hint("How many whole blocks of 64 fit in the shared 600 tokens, and which request finds none of them?")
        .task(&format!(
            r#"**The prefix cache counts.** Restart the server without flags (prefix caching is on by default in 0.34.0). In the second terminal read the counters before, run the load with the shared prefix, and read them after:

```bash
curl -s localhost:8000/metrics | grep -E '^vllm:prefix_cache_(queries|hits)'
```

```bash
timeout 900 vllm bench serve --model HuggingFaceTB/SmolLM2-360M-Instruct \
  --dataset-name random --random-prefix-len 600 --random-input-len 100 --random-output-len 100 --ignore-eos \
  --seed 1 --num-prompts 200 --request-rate 4 --percentile-metrics ttft,itl --metric-percentiles 50,99 > prefix.txt
```

```bash
curl -s localhost:8000/metrics | grep -E '^vllm:prefix_cache_(queries|hits)'
```

The page gives a counter its Prometheus name, with `_total` after it: `vllm:prefix_cache_queries_total` and `vllm:prefix_cache_hits_total`. On laptopone the server was not restarted before this run: the counters quoted here came from the default server that had already served the knee's 800 prompts, the 60 of the default-slots run and 40 more, which is why the first reading is not near zero (800 × 400 + 60 × 400 + 40 = 344 040). After your restart yours start near zero. The method is the same either way, the difference after less before. On laptopone they went from {} and {} to {} and {}:

```
{PREFIX_RUN}
```

{} queried tokens, which the benchmark's 140 000 input tokens confirm, and {} hits: 199 × 576, exactly the prediction, 81.9%. The time to first token at 4 a second was 32 ms (p50) for 700-token prompts, against 56 ms for the 400-token prompts of the knee at the same rate, because only 124 of each 700 tokens were computed. The statistics line in the server's log shows a `Prefix cache hit rate` too, but it is not this run's rate: in vLLM 0.34.0's source (`CachingMetrics` in `vllm/v1/metrics/stats.py`) it is the hit rate over the most recent 1 000 requests or so, so here it took in some 800 of the earlier prompts with no shared prefix besides these 200, and read 25.0%. Read the counters, and subtract."#,
            PREFIX_BEFORE.0,
            PREFIX_BEFORE.1,
            PREFIX_AFTER.0,
            PREFIX_AFTER.1,
            PREFIX_AFTER.0 - PREFIX_BEFORE.0,
            PREFIX_AFTER.1 - PREFIX_BEFORE.1,
        ))
        .choice(
            "refuse",
            "Predict before the next task. In part one the toy server refused with 429 and `Retry-After: 1`. vLLM 0.34.0 with `--max-num-queued-reqs` refuses with 503 and, by its documentation, sends no `Retry-After`. What does that difference tell a client?",
            &[
                "429 says this client sent too much and should come back after the time given; 503 says the server is overloaded, which another instance may not be, so a client or a load balancer should try elsewhere, choosing its own backoff with jitter since no time is given.",
                "Nothing: both mean try again, and a client should treat them alike.",
                "503 means the server has failed and should be taken out of the pool; 429 means it is merely busy.",
                "429 means the queue was full; 503 means a deadline passed, so the request should not be retried.",
            ],
            0,
            "RFC 6585 defines 429 as \"too many requests in a given amount of time\": a rate limit, about the sender, with a `Retry-After` telling it when. RFC 9110 defines 503 as \"unable to handle the request due to a temporary overload\": about the server. vLLM's choice follows from that, and its documentation says it in so many words: rejected \"with HTTP 503 so the client can retry on another instance\". Without `Retry-After`, every client picks its own wait, and if they all pick the same one, they come back together: back off exponentially, with jitter, as *Queues, admission and backpressure* showed. A 503 is temporary: taking a replica out of the pool for it turns a busy minute into lost capacity.",
        )
        .task(&format!(
            r#"**Overload, with a bound.** Restart the server with 8 slots and room for 16 requests in flight, waiting or running:

```bash
vllm serve HuggingFaceTB/SmolLM2-360M-Instruct --max-num-seqs 8 --max-num-queued-reqs 16
```

In the second terminal, 300 requests at 32 a second, far beyond what 8 slots serve:

```bash
timeout 900 vllm bench serve --model HuggingFaceTB/SmolLM2-360M-Instruct \
  --dataset-name random --random-input-len 400 --random-output-len 250 --ignore-eos --seed 1 \
  --num-prompts 300 --request-rate 32 --percentile-metrics ttft,e2el --metric-percentiles 50,99 --goodput ttft:1000 > bound.txt
```

and, while it sends (it takes about 20 s to load before it starts), in a third terminal, one request of your own:

```bash
curl -s -i localhost:8000/v1/completions -H 'Content-Type: application/json' -d '{{"model": "HuggingFaceTB/SmolLM2-360M-Instruct", "prompt": "Hallo", "max_tokens": 20}}'
```

```
{REFUSED}
```

No `Retry-After`, as the documentation says, and a body that tells the client where to go. The benchmark (shortened):

```
{BOUND_RUN}
```

244 of 300 refused, at once; the server's statistics line in the first terminal (`Running: … reqs, Waiting: … reqs`) never showed more than `Running: 8 reqs, Waiting: 8 reqs` on laptopone, sixteen in flight, the bound. The benchmark's `Peak concurrent requests: 24` is the benchmark's figure, not the server's queue: in vLLM 0.34.0's source (`vllm/benchmarks/serve.py`) it counts, on the client, the successful requests that touched each one-second bin, from start to end, and takes the largest count, so a request that finished and the one that took its place in the same second are both counted. It can exceed the bound without the server ever holding more than 16. The 56 it let in had a TTFT p50 of 1.7 s: the bound caps the wait, it does not make it short, since 8 waiting behind 8 running answers of 250 tokens is still a wait of one answer. Bound and objective have to be set together, as in part one: there a bound of 6 for 200 ms, here a bound that would have to be smaller for a first token within 1 s, which is why the goodput is 0.7 a second while the throughput is 4.4."#
        ))
        .task(&format!(
            r#"**The cold start, warm.** Stop the server. Start it again, timing it to its first answer, in one terminal; the first line starts the server in the background and keeps its pid:

```bash
start=$(date +%s.%N); vllm serve HuggingFaceTB/SmolLM2-360M-Instruct > warm.log 2>&1 & pid=$!
```

```bash
timeout 300 bash -c "until curl -sf localhost:8000/v1/completions -H 'Content-Type: application/json' -d '{{\"model\": \"HuggingFaceTB/SmolLM2-360M-Instruct\", \"prompt\": \"Hallo\", \"max_tokens\": 1}}' > /dev/null; do sleep 0.5; done" && python3 -c "import time; print(round(time.time() - $start, 1), 's to the first answer')"
```

(`timeout 300` gives up after 5 minutes if the server never answers. It was added after the run on laptopone, which used the same loop without it; this exact line was not run there.)

```
{WARM}
```

```bash
grep -E 'Loading weights took|torch.compile took|Graph capturing finished|init engine' warm.log
```

```
{WARM_LOG}
```

```bash
kill $pid
```

Then check that nothing is left on the GPU: `nvidia-smi` should list no process of yours.

```bash
nvidia-smi
```

From 22 minutes to 43 s. The weights were on the disk and in the page cache, and `torch.compile` loaded its result from `~/.cache/vllm/torch_compile_cache` in 0.18 s instead of compiling for 13.65; capturing CUDA graphs still took its 6 s, and the rest is Python, CUDA and the engine starting. That is *Autoscaling and cold starts* on one laptop: what you keep warm (weights on a local disk, the compile cache) comes off the cold start, and what is left, here about 40 s, is the floor your headroom has to cover. (Emptying the page cache too, as that lesson does, needs `sudo`; with the weights at 690 MB it would add little here.)"#
        ))
        .text(
            "**What you can do now**

- Load a server with an open and a closed loop, and say why the closed loop's percentiles hide a stall that residents would feel.
- Predict where dynamic batching loses (a light load, a delay paid for nobody) and where it wins (near the knee), and show both in two runs.
- Size a queue's bound from a latency objective and a service time, add deadlines, and count refusals and goodput under overload.
- Sweep the rate into a CSV and read off the capacity for an objective, below the ceiling you computed.
- Install vLLM, serve a model on a 4 GB GPU, read the size of its key-value cache from its log and check it by the formula.
- Find a real server's knee with `vllm bench serve`, and tell the slots' limit from the GPU's.
- Measure the prefix cache's hits from its counters and predict them from the block size.
- Bound vLLM's queue, read its 503, and say how a client should answer a 503 and a 429.
- Take a cold start apart by its stages, and say which of them a warm start removes.

**Cleaning up.** Part one: remove the build folder with `cargo clean` in `~/serving-lab`, or the whole copy with `rm -rf ~/serving-lab`. Part two, on laptopone: `rm -rf ~/vllm-lab` removes the virtual environment (about 19 GB with `download-kernels`) and the logs and results; `rm -rf ~/.cache/huggingface/hub/models--HuggingFaceTB--SmolLM2-360M-Instruct` the model; `rm -rf ~/.cache/vllm` vLLM's caches, the compile cache among them; and `rm -rf ~/.cache/pip` the about 3 GB that `download-kernels` left there, unless something else of yours uses pip's cache. `uv cache clean` empties the cache of the wheels `uv` downloaded for the install.

Next: the build, A batching inference server.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Given, LessonKind, Step};

    use super::*;

    /// Whether `given` is accepted as the answer to `key`.
    fn right(key: &str, given: &Given) -> bool {
        let id = format!("serving.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .check(given)
            == Ok(true)
    }

    /// Every task's text, joined.
    fn tasks() -> String {
        lab()
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// A number after `label` in `text`, up to the next space or comma.
    fn after(text: &str, label: &str) -> f64 {
        let rest = &text[text.find(label).unwrap_or_else(|| panic!("{label}")) + label.len()..];
        rest.split([' ', ',', '\n'])
            .find(|w| !w.is_empty())
            .unwrap()
            .parse()
            .unwrap()
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "serving.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.first(), Some(Step::Text { .. })));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        let all = tasks();
        for bin in ["toy-server", "loadgen"] {
            assert!(all.contains(&format!("--release --bin {bin}")), "{bin}");
        }
        // One command in each bash block, except where a line ends in `\`.
        for block in all.split("```bash\n").skip(1) {
            let block = block.split("```").next().unwrap();
            let lines: Vec<&str> = block.trim_end().lines().collect();
            let joined = lines
                .iter()
                .filter(|l| !l.trim_end().ends_with('\\'))
                .count();
            assert_eq!(joined, 1, "{block}");
        }
        // The generator always runs under a second guard.
        assert!(!all.contains("\ncargo run -q --release --bin loadgen"));
        // Where each part ran is said, and nothing names the laptops' old
        // names, a home folder or an address of the tailnet.
        let Step::Text { body: opening } = &lab.steps[0] else {
            unreachable!()
        };
        assert!(opening.contains("Every output shown in part one came from running it"));
        assert!(opening.contains("Every output shown in part two came from there"));
        let text = format!("{all}\n{opening}");
        for name in ["thinkpad", "acer", "/home/", "bobby"] {
            assert!(!text.to_lowercase().contains(name), "{name}");
        }
        for (at, _) in text.match_indices("100.") {
            let rest = &text[at + 4..];
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            assert!(
                digits == 0 || !rest[digits..].starts_with('.'),
                "an address at {at}"
            );
        }
    }

    #[test]
    fn part_one_says_what_its_runs_say() {
        // One request alone: t0 + t1 = 25 ms, so 40 a second.
        assert!(CURL_ONE.ends_with("generated in a batch of 1, 25 ms"));
        assert!(SERVER_LINE.contains("max batch 1, max delay 0 ms, queue unbounded"));
        // The stall: the closed loop records about 2 slow requests, the
        // open loop about 98.
        let slow = |run: &str| {
            let span = after(run, "over ");
            (after(run, "throughput ") - after(run, "goodput ")) * span
        };
        assert_eq!(slow(CLOSED_STALL).round(), 2.0);
        assert_eq!(slow(OPEN_STALL).round(), 98.0);
        assert!(after(OPEN_STALL, "p90 ") > 900.0 && after(CLOSED_STALL, "p90 ") < 60.0);
        // Nearest rank: the p99 of 160 values is the 159th, the second slowest.
        assert!(CLOSED_STALL.contains(": 160 sent;"));
        assert_eq!((0.99_f64 * 160.0).ceil(), 159.0);
        assert!(OPEN_STALL.contains("at most 2.8 ms behind schedule"));
        // Batching: on loses at 10 a second, off at 35.
        let p = |i: usize, label: &str| after(BATCH_RUNS[i].1, label);
        assert!(p(1, "p50 ") > p(0, "p50 ") + 9.0);
        assert!(p(2, "p50 ") > 1.9 * p(3, "p50 ") && p(2, "p99 ") > 200.0 && p(3, "p99 ") < 80.0);
        // A Poisson stream at 10 a second: a companion within 10 ms about
        // one time in ten.
        assert!((1.0 - (-0.1_f64).exp() - 0.095).abs() < 0.001);
        // Overload: the queue grows about 20 a second; goodput 2.9 against
        // 39.5; the bound's worst case 7 × 25 = 175 ms.
        assert!(UNBOUNDED_SERVER.contains("112 waiting"));
        assert_eq!(after(UNBOUNDED_RUN, "goodput "), 2.9);
        assert_eq!(after(BOUNDED_RUN, "goodput "), 39.5);
        assert!(BOUNDED_RUN.contains("113 refused (429), 7 expired (503)"));
        let worst = after(BOUNDED_RUN, "max ");
        assert!((175.0..180.0).contains(&worst));
        assert!(right("bound", &Given::Text("7".into())));
        assert!(!right("bound", &Given::Text("8".into())));
        // The ceiling: 8 in 60 ms.
        assert!((8.0 / 0.060 - 133.3_f64).abs() < 0.05);
        assert!(right("ceiling", &Given::Text("133".into())));
        // The knee: the highest rate with p99 at most 200 ms is 100.
        let rows: Vec<Vec<f64>> = KNEE_CSV
            .lines()
            .skip(1)
            .map(|l| l.split(',').skip(1).map(|v| v.parse().unwrap()).collect())
            .collect();
        let best = rows
            .iter()
            .filter(|r| r[6] <= 200.0)
            .map(|r| r[0])
            .fold(0.0, f64::max);
        assert_eq!(best, 100.0);
        assert!(rows.iter().all(|r| r[7] < 133.4));
        assert!(KNEE_SERVER.contains("(mean 8.0)"));
        assert!(right("slow", &Given::Choice(0)));
        assert!(right("loses", &Given::Multi(vec![0, 2])));
    }

    #[test]
    fn part_two_says_what_its_runs_say() {
        // The cache: 2 × 32 layers × 5 heads × 64 × 2 bytes a token.
        let per_token = 2 * 32 * 5 * 64 * 2;
        assert_eq!(per_token, 40_960);
        let gib = 29_440.0 * f64::from(per_token) / f64::from(1u32 << 30);
        assert!((gib - 1.12).abs() < 0.005);
        assert_eq!(460 * 64, 29_440);
        assert!((29_440.0_f64 / 8_192.0 - 3.59).abs() < 0.005);
        assert!(COLD_LOG.contains("GPU KV cache size: 29,440 tokens"));
        assert!(COLD_LOG.contains("460 KV cache blocks (1.12 GiB)"));
        assert_eq!(29_440 / 650, 45);
        assert!(right("cache", &Given::Text("1.12".into())));
        // The knee: goodput equals throughput up to 8, falls at 16.
        assert!(SWEEP[0].1 == SWEEP[0].2 && SWEEP[1].1 == SWEEP[1].2);
        assert!(SWEEP[2].2 < 0.3 * SWEEP[2].1 && SWEEP[2].5 > 3_000.0);
        assert!(RATE8.contains("Request throughput (req/s):              7.36"));
        // One slot: 1 ÷ 1.54 s is under the 1 a second that arrive.
        assert!(1000.0 / SLOTS[0].6 < 0.66);
        assert!(SLOTS[1].2 > 200.0 * SLOTS[0].2 && SLOTS[1].4 < SLOTS[0].4);
        assert!(right("slot", &Given::Choice(0)));
        // The prefix: 9 whole blocks shared by 199 requests of 700 tokens.
        let queried = PREFIX_AFTER.0 - PREFIX_BEFORE.0;
        let hits = PREFIX_AFTER.1 - PREFIX_BEFORE.1;
        assert_eq!(queried, 200.0 * 700.0);
        assert_eq!(hits, 199.0 * f64::from(600 / 64 * 64));
        assert!((hits / queried * 100.0 - 81.9).abs() < 0.05);
        assert!(right("hits", &Given::Text("82".into())));
        assert!(!right("hits", &Given::Text("85.7".into())));
        // The refusal: 503, no Retry-After; 244 of 300 refused.
        assert!(REFUSED.starts_with("HTTP/1.1 503 Service Unavailable"));
        assert!(!REFUSED.to_lowercase().contains("retry-after"));
        assert!(BOUND_RUN.contains("Failed requests:                         244"));
        assert!(right("refuse", &Given::Choice(0)));
        // The cold start: 05:10:01 to 05:32:22, of which 1 274 s downloading.
        let cold = (32 - 10) * 60 + 22 - 1;
        assert_eq!(cold, 1_341);
        assert!(cold - 1_274 - 14 - 6 < 60);
        assert!(WARM.starts_with("42.9 s"));
        assert!(sweep_table().lines().count() == 6 && slots_table().lines().count() == 4);
    }
}
