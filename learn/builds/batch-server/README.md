# batch-server

The build of the course *Inference serving*: an inference server for a
small text-generation model, written from the histogram that measures it
to the HTTP front that serves it, with the scheduling a real engine does
in between.

- **A latency histogram**: log-linear buckets with a stated relative
  error, merging, nearest-rank percentiles, and HdrHistogram's
  correction for coordinated omission.
- **A key-value cache**: generation that keeps each position's key and
  value, token for token equal to the model's own generation without
  one, at the multiply-add counts the lesson works out.
- **A paged cache**: fixed-size blocks in one pool, a block table per
  sequence, reference counts, forks that share blocks, and
  copy-on-write.
- **A queue**: bounded by requests and by tokens, with deadlines, typed
  refusals, and expired requests that never reach the model.
- **A dynamic batcher**: a maximum batch and a maximum delay, replayed on
  a virtual clock so that every batch is known to the microsecond.
- **Continuous batching**: at every step finished sequences leave,
  waiting ones join while blocks remain, new ones prefill and the rest
  decode, with preemption when the pool runs out, and every answer the
  solo run's.
- **The server and the load test**: HTTP/1.1 over `std::net` on
  127.0.0.1 with a worker thread that owns the model, `/generate` and
  `/metrics`, and an open-loop load generator that times every request
  from when it should have gone.

**The model is given**, in `src/model.rs`: a decoder of two layers, one
attention head, a width of 16 and a vocabulary of the 32 characters
`a` to `z`, space and `.,?!'`, with weights drawn from a seeded
generator and never trained. **It generates nonsense by design.** Ask
it `wanneer wordt het grofvuil opgehaald?` and it answers with sixteen
characters of gibberish, the same sixteen on every run, on every machine.
What it gives the server is what a real model gives it: one token a
step, each step attending over every position before it, a prompt that
costs more than a token, and answers you can check to the bit. Time is
given too, in `src/clock.rs`: a trait with a real clock and a virtual
one.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body you write is a `todo!`. The tests in
`tests/` are the specification. There are no dependencies, and the crate
forbids `unsafe`.

## Start

1. Copy this folder into a new repository of your own. The finished
   build is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   cp -r learn/builds/batch-server ~/code/batch-server
   cd ~/code/batch-server
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_histogram
   ```

3. Open `src/hist.rs` and `tests/m1_histogram.rs` side by side, and make
   the tests pass one at a time. To read the interface as pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.88 or later (`rustup update`).

Near the top of `src/lib.rs` an `#![allow(…)]` line is there because the
parameters and imports of a `todo!()` body are unused. Delete it when
the last `todo!` is gone. The structs you write (`Histogram`, `KvCache`,
`BlockTable`, `BlockPool`, `Queue`, `Batcher`, `Scheduler`, `Server`)
come without fields: a comment says what they must hold, and the fields
are yours to choose. Write private helpers wherever you like.

Three files are written for you and need no changes: `src/model.rs`, the
model, with its own tests (`cargo test --lib`); `src/clock.rs`, time; and
`src/main.rs`, the program that takes the measurements.

## The rules

- **Write it yourself.** No copying from vLLM, Triton, HdrHistogram or
  another server, and no asking an assistant to write the code. Ask it
  to explain an error message or a piece of Rust, the way you would ask
  a colleague. A build you did not write teaches you nothing and is
  worth nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the
  documentation again, then the test's comment.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Predict, then measure, and write both down** in the app as you go.

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. A latency histogram.** `cargo test --test m1_histogram`

`Histogram` in `src/hist.rs`: the buckets, `record`, `merge`,
`percentile` by nearest rank, and `record_corrected`. Checked against
the exact percentiles of known sets, at every precision from 1 to 12
bits, and against the lesson's stall of 10.001 s, whose correction adds
999 values.

**2. The key-value cache.** `cargo test --test m2_kv_cache`

`KvCache`, `prefill`, `decode` and `generate` in `src/kv.rs`: generation
equal to `Model::generate_uncached` token for token and logits equal to
the bit, at 38 912 multiply-adds of projections, 12 160 of attention and
8 192 of logits for the lesson's prompt of 4 and 16 new tokens.

**3. A paged cache.** `cargo test --test m3_paged`

`BlockTable`, `BlockPool`, `prefill_paged` and `decode_paged` in
`src/paged.rs`: blocks taken from the lowest free one when the last is
full, refused when none is free, given back on `free`, shared by `fork`,
copied on write; a prefill in pieces that fills the last block before
it takes a new one, and one into a shared block that counts its copy;
the lesson's four samples of one prompt in eleven blocks; and
generation through the pool equal to the model's.

**4. The queue.** `cargo test --test m4_queue`

`Request`, `Refusal`, `Queue` in `src/queue.rs`: admission by requests
and by tokens with a typed refusal for each rule, in a fixed order;
deadlines; expired requests set aside, never popped. The stretch, LIFO
under overload: `cargo test --test m4_queue -- --ignored`.

**5. The dynamic batcher.** `cargo test --test m5_batcher`

`Batcher`, `Cost` and `replay` in `src/batch.rs`: a batch when
`max_batch` wait or the oldest has waited `max_delay`, replayed on the
virtual clock with the lesson's t(b) = 20 ms + 5 ms × b, every batch's
members, start and end given by the tests. Arrivals at an instant are
pushed before the poll at that instant, and a replay ends when the last
batch is sent, without waiting for its pass to end.

**6. Continuous batching.** `cargo test --test m6_continuous`

`Scheduler` in `src/sched.rs`: expire, make room for the running (and
preempt the last admitted when there is none), admit, decode and
prefill, retire. A preempted sequence comes back before the queue's
requests. The lesson's six answers on three slots take 13 steps
continuously and 15 statically, step by step as the tests state; every
answer equals its solo run.

**7. The server and the load test.** `cargo test --test m7_server`

`src/http.rs`, `src/server.rs` and `src/load.rs`: requests and responses
byte for byte, the routes and their statuses, answers equal to solo runs
while six clients are batched together, `/metrics`, the schedules, the
report, an open loop that times from the schedule and keeps sending on
it while the answers take a second each, and the program of
`src/main.rs` run once with every flag it documents.

## Conventions

- **Time** is a `u64` of microseconds since the clock started. Nothing
  you write calls `Instant::now` or `thread::sleep`: ask the `Clock`.
  The constants `MS` and `SECOND` are in `src/clock.rs`. A thread that
  blocks in `accept` is not woken by a clock: to stop the server, set a
  flag and connect once to the server's own address, so that `accept`
  returns and the thread reads the flag (`Server::stop` says more).
- **Tokens** are `u32` below 32; `tokens_of` and `text_of` in
  `src/model.rs` turn text into tokens and back.
- **A step** gives every sequence in it one token. A request of n tokens
  takes n steps when it never waits: one prefill and n − 1 decodes. The
  last token is never run through the model, so a finished sequence's
  cache holds its prompt and n − 1 tokens.
- **Deadlines** are instants: a request with deadline d may still start
  at d and has expired after it.
- **Order** is fixed wherever the tests look: the lowest free block, the
  oldest request, the order of admission. So every step's composition is
  one answer, not one of several.
- **Statuses** follow RFC 9110: 400 for a request that is wrong, 413 for
  one too large ever to serve, 503 with `Retry-After: 1` for a server
  that is busy or a request that waited past its deadline.

## How the tests are written

No test reads a clock to judge speed. The batcher and the scheduler run
on `VirtualClock`, where waiting moves time to the instant waited for at
once: a minute of arrivals replays in a moment and gives the same
batches on any machine, however busy. Every replay runs on a thread of
its own and fails after 30 seconds rather than hang, so does every test
that talks to a server, and every server listens on 127.0.0.1 on a port
the system chooses.

The model's answers are exact, so every test that batches, pages,
preempts or serves compares its tokens with `Model::generate_uncached`
on the same prompt alone, to the token. The model is small enough that
the whole suite takes a few seconds unoptimised.

The server's tests check the protocol, the routes and the answers, not
timings; the measurements are for timings. The test of the open loop
runs it on a virtual clock that is behind the schedule, so its latencies
are known exactly and must be counted from the schedule.

## Where it is simpler than a real engine

- **The model.** Real engines run a transformer of billions of
  parameters on a GPU, where a step's cost is mostly reading the weights,
  the same for one sequence or 64; that is why batching pays. Here a step
  takes microseconds on one core, and its cost grows with the sequences
  in it, so batching saves nothing by itself. The program's `--step-ms`
  and `--seq-ms` stand in for the GPU: after a step of b sequences the
  worker waits until t0 + t1 × b has passed, the lesson's cost model.
  Every number you measure with them is the model's shape, not a GPU's.
- **Prefill.** vLLM v0.34.0 schedules the decodes first, fills what is
  left of a step's token budget (`--max-num-batched-tokens`) with
  prompts, and cuts a prompt that does not fit into chunks for later
  steps, as the lesson *Batching: static, dynamic, continuous* reads it;
  here a step has no token budget and a prefill is one piece, whatever
  its length.
- **The cache.** The paper's copy-on-write is here; vLLM v0.34.0 runs the
  samples of a request as separate requests that share a prompt's full
  blocks through prefix caching, which this server does not have. Its
  preemption is the one here, recomputation of the sequence admitted
  last, as the lesson *The key-value cache in text generation* reads it
  from the scheduler's source.
- **HTTP.** One request a connection and no streaming; a real front
  streams tokens as they come (server-sent events), keeps connections
  alive and speaks the OpenAI API.
- **Threads.** A thread a connection is fine for hundreds; a front for
  thousands uses `async` (*Async: futures and executors*).

## The program

`src/main.rs` comes with the starter and needs no changes: it stands on
your library, and each command works once the milestones it uses pass.
Build it with `--release` for every measurement:

```bash
cargo build --release
alias bs=target/release/batch-server
```

**Serve**, on 127.0.0.1 only, for a minute unless `--for` says otherwise:

```bash
bs serve --port 8080 --slots 8
```

```bash
curl -s -X POST 'http://127.0.0.1:8080/generate?max_tokens=16' -d 'wanneer wordt het grofvuil opgehaald?'
```

```bash
curl -s http://127.0.0.1:8080/metrics
```

**Load** a server, open loop or closed:

```bash
bs open 127.0.0.1:8080 --rate 20 --seconds 5
```

```bash
bs closed 127.0.0.1:8080 --users 1 --requests 100 --interval-ms 50
```

`curve`, `omission` and `sim` take the measurements below; the comment
at the top of `src/main.rs` lists every flag. `curve` and `omission`
start servers of their own, one after another, on free ports, and stop
them. Every command ends by itself within a minute.

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why. A prediction that was wrong and an
explanation of why is worth more than a right one.

**Batching off and on.** The throughput-latency curve, one slot against
eight, with each step costing 2 ms + 0.25 ms × b (the lesson's model):

```bash
bs curve --slots 1,8 --rates 20,40,80,160 --seconds 2 --step-ms 2 --seq-ms 0.25
```

Each line is a rate on a number of slots: the answers a second, the p50
and the p99. Predict from the cost model where each knee lies (16
tokens a request: what is the most a second one slot can finish, and
eight?), and the ratio of the two at 160 a second. That ratio is the
measure.

**Coordinated omission.** One stall of 1 000 ms, two thirds into a run
of 6 s at 20 a second, measured three ways: an open loop timed from the
schedule, a closed loop timed from the send, and the same closed loop
corrected by your `record_corrected`:

```bash
bs omission --rate 20 --seconds 6 --stall-ms 1000
```

Predict all three p99s first. The measure is the open loop's p99 divided
by the uncorrected closed loop's: how much the lie understates.

**Slot-steps.** 200 answers of 50 to 500 tokens on 8 slots, statically
and continuously, every step counted the same:

```bash
bs sim --requests 200 --min 50 --max 500 --slots 8 --seed 3
```

The lesson *Batching: static, dynamic, continuous* puts the idle share
of a static batch near 39% for uniform lengths; predict the steps
continuous batching saves. The measure is the share of slot-steps saved.

**Blocks.** The same run prints the most blocks in use at any step
against what a contiguous cache would reserve, 1 024 tokens a slot, 512
blocks of 16. Predict it from the mean answer before you look. The
measure is the share.

The course's server has two shared cores and no GPU: the build's page
shows what it printed, as a check that the program runs, not as a
result. On your laptops the curve and the stall come out differently,
and that is the point of measuring.

**The real thing.** The lab *Serve, batch, overload, measure* served
`HuggingFaceTB/SmolLM2-360M-Instruct` with vLLM on `laptopone` with
`--max-num-seqs 1` and with the default, and loaded it with `vllm bench
serve`. Set your ratio of eight slots to one beside the ratio you
measured there, and say what in the cost model makes them differ.

## Publishing

When all seven pass, push the repository and write its README for a
stranger:

- what it is and what it is not (a toy model, a real scheduler);
- a drawing of the pool: two sequences, their block tables, a shared
  block and the copy a write made;
- one step of continuous batching, drawn: who leaves, who joins, who
  prefills and who decodes;
- the four measurements, each with your prediction beside it and the
  machine it is from;
- what vLLM does that yours does not, from the list above.

Then enter its address in the app.
