# cluster-watch: provision, monitor, break, repair

You build a small monitoring system in the manner of Prometheus and
Alertmanager, and you prove it on a simulated cluster of sixteen GPU nodes
into which faults are injected: a disk filling, a memory leak, a failed fan,
a flapping link, a storm of ECC errors, a drifting clock, a node gone
silent. Your rules must page each fault, on the right node, in time, and
stay quiet on healthy days.

Standard library only, no `unsafe`, no dependencies. Time is virtual,
integer milliseconds, everywhere but in the program's `scrape` and `run`:
every test gives the same result on every machine. Built and tested with
Rust 1.99.1 (edition 2024).

## What is given and what you write

Given, finished and tested, each marked `GIVEN` at its top:

| File | What it is |
|---|---|
| `src/labels.rs` | label sets, the stale marker's bits |
| `src/rng.rs` | a seeded generator |
| `src/promql.rs` | the parser of the PromQL subset, to an AST |
| `src/rules.rs` | the rules format and the configuration of `watch run` |
| `src/cluster.rs` | the simulated cluster and the fault injector |
| `src/drill.rs` | the harness of milestone 7 |
| `src/main.rs` | the program |
| `rules/naive.rules` | a naive rule set, for comparison |

You write the bodies of `exposition.rs`, `chunk.rs`, `store.rs`,
`scrape.rs`, `query.rs`, `functions.rs`, `ruler.rs`, `alertmanager.rs`
and `http.rs` (each has its types, signatures and documentation, and
`todo!()` where the code goes), and the rules in `rules/cluster.rules`.
Some functions in them come written, each under a line
`// Given in the starter.`: plumbing that is not what the milestone
teaches. They are the text format's lexing of labels, values and HELP
text and its writer; the chunk decoder's reading of bits and varints;
the HTTP framing (the URL, the request, the response's head, its
`Content-Length` and its chunks); least squares and `almost_equal` of the
functions; the arithmetic of one operator; and the walk down the route
tree. That leaves about 1 450 lines of Rust for you.
The tests in `tests/` are the specification; the module documentation
says what each function follows, and where in Prometheus's or
Alertmanager's source it was read.

## Milestones

Run each with `cargo test --test <name>`.

1. **The text format** (`m1_exposition`): parse a page into families with
   typed errors and their line: `HELP` and `TYPE` once and before the
   samples, a family in one group, every series once, a histogram's
   `+Inf` bucket in order and equal to its count, the last line feed;
   20 000 damaged pages that must be answered, not panicked on.
2. **A compressed store** (`m2_store`): Prometheus's XOR chunk byte for
   byte, delta-of-delta classes and their edges, the clamp of 31 leading
   zeros, 64 significant bits written as 0; series by labels with an
   inverted index; windows across chunks; retention.
3. **Scrapes and selectors** (`m3_scrape_select`): the target's labels,
   `up`, stale markers when a series goes away or a scrape fails, the
   5-minute lookback that excludes a sample exactly 5 minutes old, ranges
   open on the left, `offset`.
4. **Functions** (`m4_functions`): `rate`, `increase` and `delta` as
   `extrapolatedRate` computes them (resets, the 1.1 threshold, never below
   zero), `deriv`, `predict_linear` from the evaluation time,
   `histogram_quantile` with Prometheus's fixes to the buckets. The test
   reproduces the 117.714 that Prometheus printed in the lesson.
5. **Aggregations, operators, recording rules**
   (`m5_aggregate_operators`): `sum by`, `without`, comparisons that
   filter, one-to-one matching with `on` and `ignoring`, and the error when
   many match one.
6. **Alerting** (`m6_alerting`): pending and firing, `for` counted from the
   first evaluation, `keep_firing_for`; Alertmanager's `group_wait`,
   `group_interval`, the 35-minute reminder of a 30-minute
   `repeat_interval`, routing, inhibition, silences.
7. **The drill** (`m7_drill`): your `rules/cluster.rules` against every
   fault, three seeds each, and twenty healthy days.
8. **A real scrape** (`m8_http`): a `GET` over `TcpStream` with one
   deadline for the whole exchange, read until the given framing says the
   response is complete, then a scrape that wants status 200 and
   `text/plain`, and tells a timeout from a refused connection; tested on
   127.0.0.1.

`cargo test` runs them all; the reference's tests ran in about 36 seconds
on the build server, shared with other work (34 of them in the drill),
once compiled, and in 58 when the machine was busier. Run the drill alone
with `cargo test --test m7_drill` while you work on the rules.

## The simulated cluster

Everything in `src/cluster.rs` is the model's choice, sized so that a good
rule can tell a fault from a healthy day and a naive one cannot. None of
its numbers is a measurement of a real machine. Each node has one GPU and
serves one page a minute to the drill: CPU time, memory, `/scratch`, the
`ib0` link's carrier changes and errors, the clock's offset, the GPU's
temperature, clock, power, throttle time and Xid counters (48, 63 and 94).
The controller serves Slurm's view: jobs running and pending, nodes up,
down and drained (its health check drains a node whose GPU logged an
Xid 48, as a site's health check would), whether each node's daemon
answers, and a histogram of the time jobs wait.

Healthy noise: a scrape misses about once in 500 (never twice in a row),
load bursts raise memory, disk and heat for 10 to 40 minutes, the disk is
purged at 70%, a link flaps about once in 20 days, the clock steps up to
3 ms about once in 10 days, a GPU logs an Xid 63 about once in 10 days and
an Xid 94 about once in 30, and a temperature reading is 12 °C too high
about once in 2 000.

The faults and the drill's deadline for each, from the fault's start to the
page:

| Fault | What happens | Alert | Deadline |
|---|---|---|---|
| `DiskFilling` | a job writes 20% of the disk an hour | `DiskFilling` | 120 min |
| `MemoryLeak` | a daemon leaks 20% of the memory an hour | `MemoryLeak` | 270 min |
| `FanFailure` | the GPU heats to its slowdown temperature and throttles | `GpuThrottled` | 20 min |
| `FlappingLink` | `ib0` flaps about once a minute | `LinkFlapping` | 30 min |
| `EccStorm` | Xid 48 at once and every 2 minutes, then 63 and 94 | `GpuEccErrors` | 5 min |
| `ClockDrift` | the offset runs away at 2 ms a minute | `ClockDrift` | 30 min |
| `SilentNode` | the node stops answering scrapes | `NodeDown` | 10 min |

The deadlines leave room for a `for` long enough to ride over the healthy
noise. A memory leak of 20% an hour cannot be told from a busy job until it
passes what jobs use, hence its long deadline. The silent node must page
exactly once: the controller's `slurm_node_responding` falls to 0 five
minutes after the node stopped, and that alert must be inhibited by
`NodeDown` (the drill's inhibition rule mutes `severity` page or ticket
alerts of a node that is down).

The drill: every minute it scrapes the seventeen targets, runs the
Alertmanager's flushes due, evaluates your rules, and hands Alertmanager
what they send. The Alertmanager routes everything to `oncall` grouped by
`alertname` and `node` with the defaults (`group_wait` 30s,
`group_interval` 5m, `repeat_interval` 4h), and `severity="ticket"` to
`tickets`. Samples older than 3 hours are dropped each hour.

## Gorilla and Prometheus

The chunk follows Facebook's Gorilla (Pelkonen and others, *Gorilla: A
Fast, Scalable, In-Memory Time Series Database*, VLDB 2015) as Prometheus
v3.16.0 implements it in `tsdb/chunkenc/xor.go`, and the two differ where
it counts for the bytes:

| | Gorilla's paper | Prometheus's `xor.go` |
|---|---|---|
| times | seconds | milliseconds |
| first time | a 64-bit block header, then a 14-bit delta | a signed varint |
| second time | (with the first) | an unsigned varint delta |
| delta-of-delta classes | `10` + 7 bits, `110` + 9, `1110` + 12, `1111` + 32 | `10` + 14 bits, `110` + 17, `1110` + 20, `1111` + 64 |
| class ranges | [−63, 64], [−255, 256], [−2047, 2048] | [−8 191, 8 192], [−65 535, 65 536], [−524 287, 524 288] |
| values | XOR with 5 bits of leading zeros, 6 of length | the same; leading zeros above 31 written as 31, a length of 64 as 0 |

The paper reports 1.37 bytes a point on Facebook's data, against 16
uncompressed. No byte of this build was compared with a chunk written by
Prometheus itself: the tests' bytes come from a separate model of
`xor.go` written from its source.

## What this build leaves out

Native histograms, `group_left`, `and`/`or`/`unless`, regular expressions
beyond fully anchored alternatives (`a|b`), `!~`, subqueries, the
`anchored` and `smoothed` modifiers, page timestamps (the scrape's time is
always used; Prometheus honours them by default), the immediate flush of a
group whose alert is older than `group_wait`, Prometheus's periodic resends
of firing alerts, templates, retries, `resolve_timeout`, clustering, and
storage on disk. The rules format is this build's own, with the YAML
format's fields.

## The program

```
cargo run --release -- scrape http://127.0.0.1:9100/metrics
cargo run --release -- run --config watch.conf --minutes 10
cargo run --release -- measure bytes
cargo run --release -- measure speed
cargo run --release -- measure detect
cargo run --release -- measure false
```

`watch.conf` is `key: value` lines: `scrape_interval: 15s`,
`evaluation_interval: 15s`, `target: node http://127.0.0.1:9100/metrics`
(one line a target), `rules: cluster.rules`. `run` prints each scrape,
each alert and each notification.

Optional, on a machine of your own: run a real node_exporter and point
`watch scrape` at it, then run Prometheus beside `watch run` on the same
target and compare `increase(...)` at the same instants. The tests do not
need either.

Expect the two to differ a little, for two reasons. The scrapes are not
aligned: the two programs start their scrapes at different instants, so
their samples fall at other times within each interval, and
`extrapolatedRate` extrapolates from different first and last samples
across the same window. And Prometheus v3.16.0 can use a series' start
timestamp (`promql/functions.go`, `startTimestamps` and
`isStartTimestampReset`) when computing `rate` and `increase`, to tell a
counter that restarted; this build has no start timestamps and sees a
reset only as a value that went down. A close agreement is the
test; equality is not expected.

## Measures

Taken with the reference on the build server (an ARM machine shared with
other work, under `nice`), with `cargo run --release -- measure …`, once
each. Predict yours before you run them; the speeds depend on the machine,
the counts do not.

| Measure | The reference |
|---|---|
| bytes a sample, a day of the simulated cluster at 1m (302 series) | 2.40 |
| bytes a sample, a constant series at 15 s (12 000 samples) | 0.385 |
| Gorilla's paper, and a raw (time, value) pair | 1.37 and 16 |
| appends a second, 1 000 series over 6 h at 15 s | about 3.6 million |
| queries a second, `sum by (node) (rate(x_total[5m]))` over those | about 234 |
| false pages over 100 healthy days, `cluster.rules` | 0 |
| false pages over 100 healthy days, `naive.rules` | 7 623 |

Detection, in minutes from the fault's start to the page, over seeds 1
to 10 (`measure detect`):

| Fault | Alert | `for` | Deadline | Min | Median | Max |
|---|---|---|---|---|---|---|
| `DiskFilling` | `DiskFilling` | 10m | 120 | 24.5 | 27.8 | 30.9 |
| `MemoryLeak` | `MemoryLeak` | 5m | 270 | 105.9 | 137.9 | 196.9 |
| `FanFailure` | `GpuThrottled` | 5m | 20 | 8.5 | 9.1 | 9.9 |
| `FlappingLink` | `LinkFlapping` | 5m | 30 | 6.2 | 8.1 | 14.9 |
| `EccStorm` | `GpuEccErrors` | none | 5 | 0.5 | 0.9 | 1.2 |
| `ClockDrift` | `ClockDrift` | 5m | 30 | 12.5 | 12.9 | 13.2 |
| `SilentNode` | `NodeDown` | 3m | 10 | 3.5 | 3.9 | 4.2 |

The naive set's 7 623 pages by alert: `NodeDown` 4 589, `DiskFilling`
1 812, `MemoryLeak` 882, `GpuEccErrors` 231, `LinkFlapping` 70,
`GpuThrottled` 27, `ClockDrift` 12. Which healthy behaviour is behind each
is for your write-up.

## Write-up

Answer in a few paragraphs, with your numbers:

1. Your bytes a sample on the simulated cluster and on a constant series,
   against Gorilla's 1.37 and the raw 16. Which metrics cost the most, and
   why?
2. For each fault: the rule that caught it, the `for` you chose, and the
   detection time from `measure detect` against the deadline. Which
   deadline was the hardest to meet without paging on a healthy day?
3. `measure false`: your rules against `naive.rules` over 100 healthy days.
   Name the healthy behaviour behind each of the naive set's false pages.
4. One thing Prometheus does that this build does not, and a fault it
   would catch that this build misses.
