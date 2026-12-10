# The capstone lab

The material of the lab "A failure drill at a terminal" in the course
"Capstone": three short Rust programs with no dependencies. `serve` is
Drukte's forecast server in small, `load` drives it at a rate you choose,
and `budget` turns two scrapes of its metrics into an indicator, an error
budget and a burn rate. The lab lesson in Learn says what to predict before
each run and what to look for after it.

Everything runs on `127.0.0.1` only, for seconds, in a few tens of MB of
memory. The programs use only Rust's standard library, so they build on
macOS as on Linux; they were run on Linux. Nothing listens on any other
address.

## Setting up

The programs need Rust 1.88 or newer (`cargo`) and `curl`. Copy the folder
out of the repository, so the work is your own, and run everything from
inside it:

```bash
cp -r learn/labs/capstone ~/capstone-lab
```

```bash
cd ~/capstone-lab
```

```bash
cargo build --release
```

The programs are then `./target/release/serve`, `./target/release/load`
and `./target/release/budget`. If `cargo` answers that it could not choose
a version, the machine has a toolchain for the repository only and no
default one: `rustup default stable` sets one (a download), or name the
one you have, as in `RUSTUP_TOOLCHAIN=1.99.1 cargo build --release`.

## The files

| File | What it holds |
| --- | --- |
| `src/lib.rs` | The port (28471), the histogram's bounds, SplitMix64 (a fixed generator) and the reading of `--name value` arguments |
| `src/bin/serve.rs` | The server: one thread that accepts and routes, a bounded queue, a fixed pool of workers, the metrics, the faults |
| `src/bin/load.rs` | The load generator: the schedule from a seed, open loop or closed loop, the percentiles |
| `src/bin/budget.rs` | The indicator, the budget and the burn rate from two scrapes |

## The programs

| Command | What it does |
| --- | --- |
| `serve [--port P] [--workers W] [--queue Q] [--mean-ms M] [--seed S]` | Listens on 127.0.0.1:P (28471) with W workers (2), a queue of at most Q waiting requests (20) and service times drawn from an exponential distribution with a mean of M ms (20), from seed S (1). Stop it with Ctrl-C |
| `load --rate R [--seconds D] [--seed S] [--port P]` | Open loop: draws arrivals at random at R a second for D seconds (10) from seed S (1), sends each at its scheduled time, and times it from that time |
| `load ... --closed [--clients C]` | Closed loop: C clients (4) share the same schedule, each waits for its answer before it sends again, and times each request from its real send |
| `budget BEFORE AFTER [--objective P] [--within S] [--period N]` | From two scrapes saved in files: the requests between them, the indicator against an objective of P% (99.5), the budget spent and the burn rate. Without `--within`, a good request is one answered without a 5xx code; with `--within S`, one answered with 200 within S seconds, which must be a bound of the histogram. `--period N` also gives the share of the budget of N requests that was spent |

`serve` answers these paths:

| Path | Answer |
| --- | --- |
| `/forecast?station=S&hour=H` | Check-ins expected at station S (0 to 399) in hour H of the week (0 to 167, Monday 00:00 is 0), from a small table, as JSON; 503 with `Retry-After: 1` when the queue is full; 400 for a station or hour out of range |
| `/metrics` | The metrics in Prometheus's text format, version 0.0.4: `drukte_requests_total` (a counter, by code), `drukte_request_duration_seconds` (a histogram, by code, with 0.2 s among its bounds) and `drukte_queue_length` (a gauge). A code appears once a forecast has been answered with it |
| `/fault?kind=slow&seconds=N` | For N seconds (1 to 60), every service that starts takes 300 ms longer |
| `/fault?kind=error&seconds=N` | For N seconds, every forecast a worker takes is answered with 500 at once |
| `/fault?kind=stop&seconds=N` | For N seconds, the server closes its listening socket: new connections are refused, and the requests already queued are still answered |

The fault path is the lab's control for its drills. A real server would
never offer one to the world; this one listens on 127.0.0.1 only.

`load` reports the percentiles of the requests answered with 200 by nearest
rank: the 99th percentile of 1 000 answers is the 990th fastest. A request
that gets no answer (connection refused or reset, or no reply in 10 s) is
counted as `no answer`.

## Clean up

The programs write no files of their own; the scrapes you save with `curl`
are yours to delete. Remove the build when you are done:

```bash
rm -rf target
```
