# A data and training platform, end to end

The last build of the course has no answer at the back. What you build in
the end is **your** system: your builds of the earlier stages joined into
one platform that runs across your machines, measured against objectives
you wrote down first, broken on purpose, and written up. It may be Drukte,
the worked example of the course (forecasts of how busy each of 400
stations will be in each hour of the week, from the gates' check-ins), or a
system of your own of the same shape: events in, a table, a nightly model,
an answer, a dashboard.

This crate gives you the **seams**. Each hand-over of the design is a trait
with its contract written down and tested: an event log, a table, a
trainer, a model registry, a server core and metrics. You write the simple
implementations first, in memory and in one directory, until the tests of
eight milestones pass and the whole platform runs in one process and
survives a fault in each part. Then you swap the simple parts for adapters
around your own builds, which must pass the same contract tests, run the
platform across machines, measure it, drill it and report on it. Those last
six milestones have no tests: they are marked against the rubric at the end
of this file, by you first.

It is standard library only, no `unsafe`, and about 1 200 lines for you in
the tested milestones.

## What is not on this branch

Stages three and four of the app ("Compute at scale" and "Infrastructure")
are not written yet, and neither is the build of "Lakehouse tables". This
README names their builds and lessons by their titles only, and says what a
step needs from them where it needs it:

- "A transaction log with time travel" (the build of "Lakehouse tables"),
  whose table an adapter of milestone 2's trait wraps;
- "A heat solver with a scaling study" ("Parallel programming") and
  "Data-parallel training, by hand and then with DDP" ("Distributed
  training"), whose way of spreading work an adapter of the trainer uses;
- "A batching inference server" ("Inference serving"), around which a
  server core can be adapted;
- "A cluster on your own laptops, and a backfill simulator" ("Schedulers:
  Slurm and Kubernetes"), on which the nightly run is scheduled, and
  "Provision, monitor, break, repair" ("Operating a cluster"), which
  watches the platform.

The builds of stage two are here: "A log like Kafka's, and a stream
processor on it" (`learn/builds/stream-log`), "A small vectorised query
engine" (`learn/builds/query-engine`), "A columnar file reader"
(`learn/builds/parquet-reader`) and "A mini map-reduce with a real shuffle"
(`learn/builds/mini-mapreduce`).

Until the others are written, the second milestone without tests can wrap
"A log like Kafka's, and a stream processor on it" as the event log and "A
mini map-reduce with a real shuffle" as the trainer, in a crate of your own
that depends on this one by its path (`platform = { path = "..." }`) to use
the contract tests' macros. For the third, this crate has no network in it:
put HTTP in front of the server core and the log yourself, and keep the
folders of the table and the registry on one machine, since their commit is
a hard link, which not every network filesystem makes atomically.

## The milestones

Eight with tests, in the order they are built. Each is done when its command
passes and the earlier ones still do.

| | Milestone | Command | Lesson |
|---|---|---|---|
| 1 | The event log's contract | `cargo test --test m1_log` | The data path |
| 2 | The table: idempotent commits, snapshots that do not move | `cargo test --test m2_table` | The data path |
| 3 | The ingest loop, effectively once under every crash point | `cargo test --test m3_ingest` | The data path |
| 4 | The hour of the week, and training in parts | `cargo test --test m4_training` | The training path, The serving path |
| 5 | The registry and the gate | `cargo test --test m5_registry` | The training path |
| 6 | The server core | `cargo test --test m6_server` | The serving path |
| 7 | Metrics and the budget | `cargo test --test m7_metrics` | Operations: metrics, alerts, a failure drill |
| 8 | The drill, in one process | `cargo test --test m8_drill` | Operations: metrics, alerts, a failure drill |

Six without tests, marked against the rubric below:

| | Milestone | Lesson |
|---|---|---|
| R1 | The design document | Design: the write-up before the code |
| R2 | Adapters around two of your own builds, passing the contract tests | The data path, The training path |
| R3 | The platform running across at least two machines | The training path, The serving path |
| R4 | The four objectives measured as the measurement plan says | Operations: metrics, alerts, a failure drill |
| R5 | One failure drill on the running system, with its record | Operations: metrics, alerts, a failure drill |
| R6 | The report | The report: what you measured and what you would change |

## How to start

Copy the crate into a repository of your own, so that the build is yours
from its first commit, and run the first milestone:

```bash
cp -r learn/builds/platform ~/code/platform
```

```bash
cd ~/code/platform && git init && cargo test --test m1_log
```

Every test fails at the `todo!()` of a body you have yet to write. Open
`src/log.rs` beside `tests/m1_log.rs` and `src/contract/log.rs`.

## What is given, and what is yours

Given, and marked so at the top of each file: `error.rs`, `clock.rs` (a
logical clock), `record.rs` (the records of the worked example: a check-in,
a forecast request and its outcome, the model of sums and counts, the
lineage), `fault.rs` (the fault-injecting wrapper), `temp.rs`,
`checksum.rs` (SHA-256, so that the crate needs no dependency) and
`contract/`. The traits in the other files are given too, with their
contracts; their bodies are yours: `log.rs`, `table.rs`, `ingest.rs`,
`week.rs`, `train.rs`, `registry.rs`, `server.rs`, `metrics.rs`, `slo.rs`
and `platform.rs`. Where a struct says "Your fields.", the fields are your
choice.

## Conventions

- Event times and requested hours are seconds since 1970-01-01 00:00 UTC.
  Clock times, commit times and deadlines are milliseconds since then.
- The hour of the week is Amsterdam's, Monday 00:00 as hour 0, with EU
  summer time from 01:00 UTC on the last Sunday of March to 01:00 UTC on the
  last Sunday of October. Training and serving call the one function,
  `hour_of_week`.
- Stations are 0 to 399. A check-in is counted in the model when its kind
  is `in`.
- The writer of partition p is `drukte-writer/checkins/p`, and its sequence
  is the next offset it has not read: the `appId` and `version` of Delta's
  `txn` action.
- A model is published as a version with the SHA-256 of its bytes and its
  lineage, and becomes visible only when a pointer names it.
- A request that waited past its deadline is dropped and counted as 504, a
  refusal is 503 with a retry-after of 1 second, a station that does not
  exist 400. These codes are the build's choices.

## How the tests are written

No test sleeps or reads the wall clock: time is a number the test moves.
No test opens a network port. Every folder a test makes is under the
system's temporary folder, has a name no other test uses, and is removed
when the test ends, also when it fails. The data are drawn from a fixed
generator, so every run sees the same check-ins. The whole suite takes
under half a minute in a debug build, most of it milestone 8's drill.

**The contract tests** are in `src/contract/`, one function for each clause
of a trait, generic over the implementation, and a macro that makes a test
of each. A milestone's file runs them on your simple part:

```rust
platform::table_contract!(Held::in_dir("table", DirTable::create));
```

**The fault wrapper**, `Faulty`, wraps any part and fails the n-th call
through it before its effect, or after it (the effect happened, the answer
is lost), delays it on the logical clock, or takes a part down. Milestone 3
runs the writer once without faults to count its calls, then once for every
call and both kinds of failure, starting a new writer on a reopened table
after each crash, and checks that every check-in is in the table once.

## The milestones in more detail

**1. The event log.** `MemLog`, `partition_for` and `produce`: offsets from
0 in each partition, records back byte for byte, reads that stop at `max`
and at the end, errors for a partition that does not exist and an offset
past the end. A lost answer and a retry are two records: the log is at
least once.

**2. The table.** `DirTable` in one directory, as a table format keeps one:
a data file a commit, written first under a unique name, and a commit file
for each version, created whole and only if absent (a temporary file, then
`std::fs::hard_link`, which fails if the name exists). A batch whose
writer's sequence is in already adds nothing. A snapshot does not move. Two
handles on one folder never lose a commit; what a crash leaves is ignored;
nothing is rewritten. `version_at` is the snapshot "as of" a time.

**3. The ingest loop.** `Ingest`: one batch of one partition a step, the
partitions in turn; broken records quarantined with their partition, offset
and reason; a check-in sent twice dropped within an hour of event time and
counted; the commit carrying the position; the window rebuilt from the
table when a writer starts. Every crash point the wrapper can inject leaves
each check-in in the table once.

**4. Training in parts.** `hour_of_week` and `hours_of_week` first, checked
against Python's `zoneinfo` at every change of the clock from 2020 to 2030.
Then `Average`, `Merge`, `split` and `train`: every split of the files gives
the same model to the last bit, a part whose answer was lost and which is
retried counts once, a part that fails every attempt fails the run, and the
lineage names the version, its time, the range, the files and the rows.

**5. The registry and the gate.** `DirRegistry`: write, read back, then
point; a version left without a pointer is invisible and never reused;
bytes that do not match their checksum are refused; a rollback is one more
pointer. `mae`, `gate` and `release`: the training lesson's numbers, a
baseline of 9.8, a model in service at 7.6 and a tolerance of 0.2 (the
build's choice): 7.4 is published, 8.3 refused.

**6. The server core.** `Server`: not ready without a model; a bounded
queue that refuses at once when full; a request past its deadline dropped
without its work; answers naming their version and snapshot, from the
model in service when the drain began; the old model kept when the
registry fails; `stale` past 30 hours from the snapshot.

**7. Metrics and the budget.** `TextMetrics`: the text format, exactly, with
its escaping, order and `+Inf` bucket. `slo`: the indicator, the budget
(Drukte may fail 270 000 requests in 30 days), burn rates and the shares a
rule consumes (2%, 5% and 10%), when a rule fires, `histogram_quantile`'s
interpolation, and why replicas' buckets are added and their percentiles
never averaged.

**8. The drill.** `Platform`: the writer restarted after any failure, the
nightly run with its held-out week and baseline, the refresh, the serving
loop, and the metrics of all of them. The tests send a month of check-ins
six hours at a time and break the log, the table, the trainer, the registry
and the server in turn. After each: no check-in lost or doubled, a model
published or the old one kept, every request answered, refused or timed
out, and counted.

## Running the tests harder

The tested platform runs on one thread, on purpose: the logical clock makes
every failure reproducible. Concurrency arrives with your adapters (two
handles on one table directory are tested in milestone 2; two processes on
one registry folder are not). Run milestones 3 and 8 in a loop while you
change the writer, and run your adapters' contract tests against the real
services, on the real network, many times: a race that shows once in a
hundred runs is a race.

## The platform across your machines

Your machines, as the report lesson lists them: laptopone (Ryzen 7 5700U,
16 threads, 14 GB, an RTX 3050 Ti with 4 GB), laptoptwo (Core i5-8265U, 8
threads, 7 GB, an MX150 with 2 GB) and laptopthree (Core i7-10510U, 8
threads, 31 GB, no Nvidia GPU), the three on Ubuntu 26.04, and a 2-core ARM
server with 12 GB. Nothing in Drukte needs a GPU; a model of yours that
does must fit in 4 GB. A layout that keeps the spare of the N + 1 apart:
the log and the writer on the server, which is always on; the nightly run
spread over the laptops; one serving replica on each of two laptops. Put
your own layout, and why, in the design document.

## The measurements

Predict each before you measure it, and record both on the build's page
with a note of how you got the prediction and on which machines. Measure as
the measurement plan of your design document says, with a release build.

**End-to-end freshness at the 99th percentile.** Send check-ins at the mean
rate of 28 a second (and, if you can, at the peak of 67) for at least an
hour, and read the 99th percentile of `drukte_event_age_seconds` with
`histogram_quantile`, as the operations lesson does. Predict it from the
budget of the design lesson: the commit interval and the commit's time.

**Serving latency at the 99th percentile at the stated peak.** Open loop,
50 requests a second for 10 minutes after a minute of warm-up, three runs,
the worst quoted. Predict it from the queueing of the serving lesson, with
the μ you measured for one replica.

**Training time against workers.** The nightly run on 1, 2, … workers, up to
all your laptops, three runs each; record the efficiency at your largest
count, E = T(1) ÷ (p × T(p)), and set T(1) beside the time of a competent
single-threaded program. Predict the count past which adding a machine
slows the run.

**The budget your drill spent.** The share of the 30-day error budget of
the objective your drill hit, from the counters. Predict it in the drill's
plan, before the drill.

## What the write-up must contain

The report of R6, in the order of the report lesson: the claim, what it is,
the objectives, the measurements, the drill, what went wrong, what you
would change, how to repeat it. And a README for the repository that a
stranger can follow in fifteen minutes.

## The rubric

Mark each line **missing**, **adequate** or **strong**. Mark your own work
first; it is the only marking a portfolio needs before an interview.

### R1. The design document

The parts, in the design lesson's order: context, goals and non-goals,
requirements, estimates, budgets, the design, alternatives, risks, a
measurement plan and milestones.

- **Parts**: missing if any part is absent; adequate with every part;
  strong when each part is written for your system, not copied from
  Drukte's.
- **Requirements**: missing without numbers; adequate with four objectives
  as numbers; strong when each is an indicator of good over all events,
  measured at a stated place, with a target over a window.
- **Estimates and budgets**: missing without arithmetic; adequate with
  written inputs and their results; strong when every objective is split
  over its stages and the tight stage is named.
- **Alternatives and risks**: missing without them; adequate with a list;
  strong when each alternative is turned down for a reason tied to a goal,
  and the worst risk has its cheapest experiment, done first.
- **Measurement plan**: missing without one; adequate with what is
  measured; strong when the load, the place and the line of failure were
  written before measuring.

### R2. Adapters around your own builds

- **Adapters**: missing with none; adequate with one adapter that passes
  its trait's contract tests; strong with two or more, each around one of
  your earlier builds, passing them through the same macro as the simple
  part.
- **Honesty**: missing if a contract test was changed to pass; adequate
  when every test passes as written; strong when what an adapter cannot
  promise (a log that deletes by retention, a table that compacts) is
  written beside it, with the test that shows it.

### R3. Across machines

- **Spread**: missing on one machine; adequate on two, with the layout
  drawn; strong when no two replicas of one part share a machine and the
  layout says why.
- **Repeatable**: missing if it was set up by hand and not written down;
  adequate with written steps; strong when one command per machine brings
  its part up.

### R4. The four objectives measured

- **Coverage**: missing if an objective is not measured; adequate with all
  four measured; strong when each is measured as the plan says, at its
  rate, over its window, at its place, or says plainly where it was not.
- **Evidence**: missing without raw results; adequate with summaries;
  strong with the raw results kept and the commands that made them.

### R5. A failure drill on the running system

- **Plan**: missing if it was not written before; adequate with a
  hypothesis; strong with steady state, hypothesis, blast radius, abort
  line, injection and the budget it may spend.
- **Record**: missing without one; adequate with what happened; strong as a
  blameless record: what was expected, what the dashboards showed and when,
  the budget spent, and what changes.

### R6. The report

As the report lesson gives it:

- **The claim**: missing if the first paragraph has no number; adequate with numbers; strong with numbers, conditions and what was not measured.
- **Objectives**: missing without the table; adequate with measured values; strong when every "met" matches the objective's own rate, window and place.
- **Conditions**: missing without the machines; adequate with machines and load; strong with versions, warm-up, runs and spread, enough to repeat it.
- **Statistics**: missing if means stand alone; adequate with percentiles; strong with intervals and n for every rate, and differences tested.
- **Baseline**: missing without one; adequate with one; strong when its absolute time stands beside the speed-up, and it is reported where it wins.
- **Graphs**: missing without units; adequate with units and points; strong when every cut or logarithmic axis says so and compared graphs share a scale.
- **Limits and changes**: missing if nothing is said to fail; adequate with a list; strong when the changes are ordered by measured cost.
- **Repeatability**: missing without commands; adequate with commands; strong when a stranger repeats a number from the raw results in fifteen minutes.

## The reference

`learn/builds/.reference/platform` holds a reference solution of the eight
tested milestones, in memory and in one directory. It proves the tests can
pass. It does not contain the six milestones of the rubric: those are yours
alone, and there is no reference for them. Do not open it before you have
finished.
