# The inference serving lab

The material of the lab "Serve, batch, overload, measure" in the course
"Inference serving". The lab lesson in Learn says what to predict before
each run and what to look for after it. Part one uses only what is in
this folder: a toy model server and a load generator in Rust with the
standard library. Part two serves a real model with vLLM on a laptop with
an Nvidia GPU; nothing of it is in this folder, the lesson gives every
command.

## Setting up

The programs need Rust 1.88 or newer (`cargo`) and nothing else: no
crates are downloaded. Copy the folder out of the repository, so the work
is your own, and run everything from inside it:

```bash
cp -r learn/labs/serving ~/serving-lab
```

```bash
cd ~/serving-lab
```

```bash
cargo build --release
```

Every program is run as `cargo run -q --release --bin <name> -- ...`;
`-q` keeps Cargo's own lines out of the output.

## The files

| File | What it is |
| --- | --- |
| `src/lib.rs` | What the two programs share: one HTTP/1.1 request a connection, the batcher's rule for taking a batch off the queue (oldest first, expired ones set apart), nearest-rank percentiles, `--flag value` options |
| `src/bin/toy-server.rs` | `toy-server [flags]`: a server whose "model" sleeps t0 + t1 × b ms for a batch of b; a dynamic batcher (`--max-batch`, `--max-delay`), a queue that may be bounded (`--queue`, then 429) and deadlines (`--deadline`, then 503), an injected stall (`--stall-every`, `--stall`), and `GET /metrics` |
| `src/bin/loadgen.rs` | `loadgen open ADDR RATE SECONDS`: Poisson arrivals on a schedule, each request timed from when it should have gone; `loadgen closed ADDR USERS SECONDS`: users that wait for each answer; both print statuses, percentiles, a line a second, throughput and goodput, and `--csv FILE` adds a row |

The defaults of `toy-server`: `--t0 20 --t1 5` (ms, the cost model of the
lesson on batching), `--max-batch 1` (no batching), `--max-delay 0`,
`--queue 0` (no bound), `--deadline 0` (none), no stall, `--port 0` (a free
port the system chooses, printed on the first line), `--for 300` (seconds,
then it stops by itself). `loadgen` counts a 200 as good when it came
within `--slo` ms (200 unless given); its arrivals come from `--seed` (1
unless given), so a run sends the same schedule every time.

`cargo test --release` checks the request parser, the batcher's rule,
the percentiles and that the schedule has its rate.

## What was run where

Part one ran on the course's 2-core ARM server (Rust 1.99.1), with
other sessions busy on the same two cores, so its timings are about.
Part two ran on the laptop `laptopone` (Ryzen 7 5700U, Nvidia RTX 3050
Ti with 4 GB, driver 595.112.07, Ubuntu 26.04.1), with vLLM 0.34.0 and
PyTorch 2.14.0 for CUDA 13.2 in a virtual environment made by `uv`
0.13.13, serving `HuggingFaceTB/SmolLM2-360M-Instruct` with its defaults
unless a step names a flag. Everything it quotes came from those runs:
the start-up log, one request with `curl`, `vllm bench serve` at four
rates, one slot against the default, the prefix-cache counters, a refusal
under `--max-num-queued-reqs`, and a cold and a warm start. Not run: the
install of `uv` itself (it was already there), and emptying the page
cache before the cold start (that needs `sudo`; the first start was cold
anyway, since it downloaded the weights). The lesson says where the
laptop did something other than what the course's lessons led us to
expect. With `download-kernels` the virtual environment takes about
19 GB, about 10 GB of it fetched by `download-kernels`, which also left
about 3 GB in `~/.cache/pip`: have about 25 GB free before the install.
The section "Cleaning up" below says how to remove all of it.

## Nothing is left running

Both programs listen or connect only on 127.0.0.1. `toy-server` stops
itself after `--for` seconds; stop it sooner with Ctrl-C. `loadgen`
waits at most 10 s for any answer and sends for at most 60 s. A run of
`loadgen open` starts one short thread for each request in flight, so an
overloaded server with an unbounded queue can hold a few hundred of them
for a few seconds: keep the rates and durations the lab gives.

## Cleaning up

Part one, in `~/serving-lab`: the sweep's file and the build folder,
or the whole copy.

```bash
rm -f knee.csv
```

```bash
cargo clean
```

```bash
rm -rf ~/serving-lab
```

Part two, on the laptop: the folder with the virtual environment, logs
and results; the model; vLLM's caches (the `torch.compile` cache among
them); the about 3 GB that `vllm download-kernels` left in pip's cache
(unless something else of yours uses it); and the wheels `uv` kept in its
own cache.

```bash
rm -rf ~/vllm-lab
```

```bash
rm -rf ~/.cache/huggingface/hub/models--HuggingFaceTB--SmolLM2-360M-Instruct
```

```bash
rm -rf ~/.cache/vllm
```

```bash
rm -rf ~/.cache/pip
```

```bash
uv cache clean
```
