# Assignments: "Capstone" (course id `capstone`)

Six lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source, and parts were
written from memory: check every fact, formula, default and quotation
yourself and say in your report where an outline was wrong. The
sources, by kind of statement:

- practice of reliability (indicators, objectives, error budgets, burn
  rates, the golden signals, postmortems): "Site Reliability
  Engineering" and "The Site Reliability Workbook" (Google; free at
  sre.google), by chapter, quoted with the chapter named;
- queueing formulas: a named textbook or a page you can cite, AND a
  computation of your own (a figure's discrete-event simulation with a
  fixed generator must agree with the formula within a stated
  tolerance, in a test);
- Prometheus (metric types, the text exposition format, `rate`,
  `histogram_quantile` and its interpolation): the Prometheus
  documentation of ONE named version;
- anything said of a tool of stages two to four: that tool's own
  documentation, or the lesson of this app that teaches it, by title;
- every number in a worked example: computed in a test of your file.
  A rate, size or latency of the worked example is the EXAMPLE'S
  CHOICE and is presented as such, never as a measurement.

This is the last course. It ties stages two to four together, so it
has no fixed answer: the lessons teach how to design, measure and
write up ONE system, and the build is a specification with a rubric
and a skeleton of contracts. The learner has finished Foundation and
"Data systems" (stage two: "File formats and memory layout", "Query
execution", "Distributed dataflow", "Streaming and logs", "Lakehouse
tables"), and by the time he reaches this course also "Compute at
scale" (stage three: "Parallel programming", "GPUs", "Distributed
training", "Inference serving") and "Infrastructure" (stage four:
"Schedulers: Slurm and Kubernetes", "Networks and interconnects",
"Storage systems", "Operating a cluster", "Datacentre and hardware").

**Stages three and four are not written on this branch.** Refer to
their courses and lessons ONLY by the titles in
`crates/learn-content/src/map.rs`, in the form *the lesson "Queues,
admission and backpressure" of "Inference serving"*, never by what
you guess they contain; teach here, briefly and from a source,
whatever a step needs from them. Stage two is written: read the
lesson you lean on and use its words. Its builds, by title: "A
columnar file reader" (`learn/builds/parquet-reader`), "A small
vectorised query engine" (`learn/builds/query-engine`), "A mini
map-reduce with a real shuffle" (`learn/builds/mini-mapreduce`), "A
log like Kafka's, and a stream processor on it"
(`learn/builds/stream-log`), and "A transaction log with time travel"
(`learn/builds/table-log`, being written on another branch: by title
only).

The worked example of the whole course (use it in every lesson; its
numbers are choices, fixed here so that the lessons agree):

> **Drukte** ("how busy"): a platform that forecasts how busy each
> station of a public-transport network will be in each hour, from
> the stage's check-in events. 400 stations. Events
> `{trip_id, card_id, station_id, event_time, kind}` arrive on the
> topic `checkins`: 2 400 000 a day on average (about 28 a second),
> with a peak hour that carries 10 % of the day (about 67 a second),
> each about 100 bytes as a record. They land in a lakehouse table
> `trips_events`. Every night a training job reads one snapshot of
> the table and fits a forecast of check-ins for each station and
> hour of the week; the model is published with its lineage. A server
> answers "how busy will station s be at hour h" from the newest
> model: 50 requests a second at peak. A dashboard shows whether all
> of this is healthy.
>
> Its objectives: **freshness**: 99 % of events are queryable in the
> table within 5 minutes of their event time; **serving latency**:
> 99 % of requests answered within 200 ms; **availability**: 99.5 % of
> requests answered without error over 30 days; **training**: a new
> model every day by 06:00, trained on the snapshot of 00:00.
>
> His machines, as the stage "Infrastructure" uses them: his
> laptops as a small cluster, some of them with a GPU, and a 2-core
> ARM server. Nothing here needs more.

The model in the example is deliberately small (an average for each
station and hour of the week, later a regression): the course is
about the system around a model. Say so once.

Files are `crates/learn-content/src/capstone/<file>.rs`; lesson ids
are `capstone.<name>`. Every lesson has, besides its figures, one
**worked example** carried through its steps (a piece of Drukte's
design document, written out), and ends its last step with one line
of what the learner now writes for HIS system. He may build Drukte or
a system of his own of the same shape; say so in lesson 1.

## 1. design.rs · `capstone.design` · prefix `cdes-` · "Design: the write-up before the code"

Cover: why the document comes first: it is cheap to change, it finds
the hard part before the code does, and it is the first thing a
person who hires reads (Ubl, "Design Docs at Google": what the
sections are and when a document is not worth writing, as that page
says it); the parts, each with Drukte's text as the worked example:
**context** (three sentences), **goals and non-goals** (a non-goal is
a thing one could reasonably want and will not do: "no forecasts for
single vehicles", "no exactly-once across a datacentre loss"),
**requirements as numbers**: an **indicator** (SLI: a ratio of good
events to all events, measured at a stated place), an **objective**
(SLO: a target for it over a window) from the SRE book chapter 4,
with Drukte's four; **estimates on the back of an envelope**: events
a second, mean and peak; bytes a day and a year, raw and as the
table stores them (a stated compression ratio as the example's
choice); requests a second; the rule that an estimate is one
significant digit and its inputs are written down; **budgets**: the
5-minute freshness objective split over the stages of the data path
(gate to topic, topic to batch, batch to commit, commit to visible),
and the 200 ms over the stages of a request; why percentiles do not
add: the 99th percentile of a sum is not the sum of the 99th
percentiles (it equals that sum when the stages move together; for
independent stages it is usually less, and it can be MORE when each
stage stalls rarely: show both by convolving stated distributions in
a figure), and that a request that fans out to k parts waits for the
slowest (the chance that at least one of k is slower than its own
99th percentile is 1 − 0.99ᵏ: "The Tail at Scale", with its own
example checked against the paper); **the design**: one diagram of
boxes that are processes and arrows that are named interfaces, each
arrow with what it promises (order, delivery, schema, latency);
**alternatives considered**, each turned down for a stated reason
(batch every hour against streaming; a database against a table
format; training on every commit against nightly); a decision record
as the short form (Nygard's "Documenting Architecture Decisions",
2011: its sections, from the page); **risks and the cheapest
experiment** that could kill the design, done first; **the
measurement plan**: for each objective, what is measured, where, with
what load, and what result would count as failure, written BEFORE
measuring; **milestones** cut so that the first one already carries
one record end to end (a walking skeleton), and scope cut to the
hours there are (this course: 40).
Figures, for example: `cdes-envelope` (the example's inputs as
sliders: events a day, the peak hour's share, bytes an event,
compression, retention: mean and peak rates, bytes a day and stored
after the retention, and files a day at a commit interval; goals: the
retention at which storage passes a stated disk; the peak share at
which the peak rate is four times the mean); `cdes-budget` (a
request's stages in a row, each with a median and a tail he sets from
a few shapes; the figure convolves them exactly on a grid and shows
the 50th and 99th percentile of the whole against the sum of the
stages' percentiles and against the budget; goals: a split that meets
200 ms at the 99th percentile; a case where the stage percentiles sum
over budget and the whole is under it); `cdes-fanout` (a request to k
shards, each with the same latency distribution: the chance the
request sees at least one slow answer and the whole's 99th
percentile, computed; goal: the largest k at which fewer than 10 % of
requests see a slow shard); `cdes-scope` (Drukte's milestones as
cards with hours and what each needs first; he switches cards on and
off: the total hours, whether a record still travels end to end, and
which objective can no longer be measured; goal: a plan within 40
hours that keeps the end-to-end path and three of the four
measurements).
Calculations: mean and peak events a second; bytes after a year; the
allowed bad minutes of an objective over 30 days; 1 − 0.99ᵏ for a
stated k; the 99th percentile of two stages in series for a simple
stated pair of distributions.
Next: the data path.

## 2. data.rs · `capstone.data` · prefix `cdat-` · "The data path"

Cover: Drukte's data path stage by stage, each hand-over stated as a
contract and tied to the stage-two lesson that taught it (read those
lessons: `streaming/` for the log, delivery and time; `lakehouse/` for
commits, conflicts, snapshots and compaction; `formats/` for file
sizes): gates produce to the topic `checkins` (key, partitions and
order: order is kept within a station, not across); a writer consumes
batches and commits them to the table; **delivery**: the consumer
commits its offset and the table commit separately, so a crash
between them repeats or loses a batch, unless the table commit itself
records the offsets it covers (Delta's `txn` action with an
application id and a version: from the lesson that covers it and the
Delta protocol) and the writer, on restart, asks the table where it
got to: at-least-once delivery plus an idempotent commit is
effectively once; **the freshness budget** of lesson 1 against the
commit interval: a commit every T seconds makes the oldest event of a
batch wait T plus the commit time, and makes 86 400/T commits and at
least as many files a day: the trade between freshness, small files
and the cost of compaction, with Drukte's numbers; **late events**:
event time against processing time, a watermark, and what the table
does with an event that arrives after its hour was already used for
training (it is still appended; the training set is defined by a
snapshot and an event-time range, and says how late data counted);
**schema** as a contract: who may add a column, what a reader does
with a file older than the column, and a check at the writer that
refuses a batch that breaks the contract; **data quality checks as
tests that run on every batch** (counts against the topic's offsets,
null rates, ranges, duplicates by `trip_id` and `kind`) and what
happens on failure: a quarantine table, never a silent drop; **the
training set is a snapshot**: version n of the table at 00:00, named
in the model's lineage, so that the run can be repeated after the
table has moved on, for as long as retention keeps the files (the tie
to vacuum: the retention must be longer than the time one wants to
reproduce a model); **backfill**: re-running a day without doubling
it; **capacity**: partitions, writer throughput against the peak,
lag as the signal that the writer is too slow, with Drukte's
arithmetic.
Figures, for example: `cdat-once` (the writer's loop as steps: poll,
write files, commit table, commit offset; a crash he places between
any two; a toggle for "the table commit records offsets": rows in the
table against rows produced after restart; goals: a crash that
doubles a batch; the same crash with no doubling); `cdat-fresh` (a
commit interval and a commit time against a stream at Drukte's rate:
the lag of the oldest and newest event of each batch, the share of
events within 5 minutes, commits and files a day, and the files after
a nightly compaction; goals: the longest interval that still meets
the objective; the interval at which a day leaves more than 10 000
files); `cdat-late` (a stream with a late tail from a fixed sequence
and a watermark delay: events counted in their hour at training time,
events that came after, and what the forecast's input lost; goal: the
delay that leaves under 1 % out); `cdat-snapshot` (a table's versions
over a day with a vacuum retention and a training run pinned to a
version: which runs can still be reproduced on which day; goal: the
shortest retention that lets a model of seven days ago be
reproduced).
Calculations: commits a day at an interval; the worst freshness at an
interval and commit time; rows after a crash at a stated step; lag
growth when the writer does 50 events a second and the peak is 67;
storage held by retention at stated rewrite rates.
Next: the training path.

## 3. training.rs · `capstone.training` · prefix `ctrn-` · "The training path"

Cover: training as a batch job with a deadline (snapshot of 00:00,
model by 06:00): the job's parts and their budget of the six hours:
wait in the queue, read the snapshot, fit, evaluate, publish; **the
scheduler's view** (by title: "Schedulers: Slurm and Kubernetes"): a
job asks for cores, memory, GPUs and a time limit; what he writes
down for Drukte's job and how he finds the numbers (measure one
epoch small, extrapolate, say the error); **reading the data**: the
job scans a snapshot (by title: "Query execution", "File formats and
memory layout"): bytes read, column pruning and partition pruning by
event date; the loader as the usual bottleneck (by title: the lesson
"Data loading as the usual bottleneck" of "Distributed training"): a
pipeline of read, decode, batch and fit whose throughput is that of
its slowest stage, found by measuring each stage's rate alone;
**across machines**: Drukte's first model is an average for each
(station, hour of week): a sum and a count for each key, so it trains
by partitioning the snapshot's files over workers and merging their
partial sums: exactly a map and a reduce (by title: "Distributed
dataflow"), and the result is identical whatever the split, which a
test can check; a model fitted by gradient steps instead averages
gradients each step and its speed is limited by the step's
communication (by title: "Data parallelism: averaging gradients");
**scaling**: speed-up and efficiency from measured times, Amdahl with
the measured serial part (the lesson of "Performance engineering"),
and when adding a laptop makes the job slower; **failure**: a worker
dies or the job is pre-empted: restart from a **checkpoint**; the
interval that minimises expected lost time, Young's approximation
√(2 × C × M) for checkpoint cost C and mean time between failures M
(Young 1974; Daly 2006 for the refinement: read at least one and
state the assumptions), checked in a figure by simulating failures
from a fixed sequence; a retried task must not count its files twice
(idempotent merge by file id); **what a run records** so that it can
be repeated and trusted: the table and snapshot version, the
event-time range, the code's commit, the configuration, the seed,
the environment, the metrics on a held-out week, and the wall time
and machine-hours; **evaluation before publication**: the new model
against the last one and against a naive baseline (the same hour last
week) on the same held-out data, with a gate that refuses a worse
model; **the registry**: an artefact with a version, a checksum and
its lineage, published atomically (write, then point: the tie to
"create if absent" of "Lakehouse tables"), which the serving path
reads.
Figures, for example: `ctrn-pipeline` (four stages with rates he
sets and a number of loader workers: the throughput, the bottleneck
named, and the fitter's idle share; goals: make the fitter the
bottleneck; the fewest workers that do it); `ctrn-scale` (workers
against a job with a serial part, a parallel part and a cost that
grows with workers, all stated as the model's: time, speed-up and
efficiency computed, with the Amdahl curve beside; goals: the worker
count with the shortest time; the largest with efficiency over
70 %); `ctrn-checkpoint` (a job of stated length, a checkpoint cost
and a mean time between failures; failures drawn from a fixed
sequence over many simulated runs: mean finish time against the
interval, with Young's interval marked; goals: an interval within
5 % of the best; the mean time between failures under which the job
misses 06:00); `ctrn-lineage` (a finished run's record with fields
he can leave out; a "repeat the run" button that says what cannot be
determined and how the result may differ; goal: the smallest record
that repeats the run exactly).
Calculations: bytes scanned with and without pruning for a stated
layout; throughput of a pipeline from its stages; speed-up and
efficiency from two times; Young's interval for stated C and M;
machine-hours of a run.
Next: the serving path.

## 4. serving.rs · `capstone.serving` · prefix `csrv-` · "The serving path"

Cover: from the registry to an answer: the server loads a model
version, answers `GET /forecast?station=…&hour=…`, and says which
version answered; the 200 ms budget of lesson 1 spent stage by stage
on Drukte's request (network, queue, look-up or inference, encode);
**queueing decides the tail**: a server that is busy a fraction ρ of
the time makes requests wait; for random arrivals and one server with
exponentially distributed service times (M/M/1) the mean time in the
system is 1/(μ − λ), and the time in system is itself exponential,
so its 99th percentile is ln(100)/(μ − λ) (derive or cite, and check
against the figure's simulation in a test); waiting grows without
bound as ρ nears 1, which is why a service is planned at a target
utilisation well under 1; several servers (M/M/c, Erlang's C formula,
from a named source) and why one pooled queue beats separate ones;
real service times are not exponential: say what changes (the
Pollaczek–Khinchine formula for M/G/1, from a source: variability of
service time raises the wait); **the capacity plan** for Drukte: peak
50 requests a second, measured capacity of one replica at the latency
objective (he will measure it: the lab), a target utilisation, one
replica more than needed so that one may fail or be replaced
(N + 1), and the cost in machines; **overload**: what the server does
when arrivals pass capacity: a bounded queue, a deadline, and a
refusal (HTTP 429 or 503 with `Retry-After`, from the HTTP
specification RFC 9110 and RFC 6585) instead of answers that are too
late to use (by title: the lesson "Queues, admission and
backpressure" of "Inference serving"); retries that multiply load and
how a budget for retries and backoff with jitter limit it;
**changing the model safely**: the new version first answers a small
share of requests (a canary) or answers in the shadow without being
used; how many requests are needed before a difference in error rate
can be told from noise (a two-proportion calculation with stated
error rates, computed), and a rollback that is one pointer back;
**training-serving skew**: the server must compute "hour of week"
exactly as the training job did (time zone: Europe/Amsterdam and its
two clock changes a year; one function used by both, tested);
**staleness**: what the server does when no new model arrived by
06:00 (serves the old one and says so in a metric) and when the
registry is unreachable; **measuring it**: a load test with arrivals
at a fixed rate that do not wait for answers (open loop), because a
tester that waits for each answer before sending the next hides the
queue (coordinated omission: name the source you rely on, for
example Gil Tene's talk "How NOT to Measure Latency", and explain it
with a computed example).
Figures, for example: `csrv-queue` (a discrete-event simulation of c
servers with arrivals and service times from fixed sequences, the
arrival rate and c as controls: utilisation, the 50th and 99th
percentile of time in system, and the formula's values beside;
goals: the highest rate at which the 99th percentile stays under
200 ms with one server; the same met with two servers at twice that
rate); `csrv-capacity` (peak rate, a replica's measured capacity, the
target utilisation and N + 1: replicas, utilisation in normal running
and with one replica gone, and the 99th percentile in both, computed;
goal: the plan that still meets the objective with one replica
gone, with the fewest replicas); `csrv-overload` (arrivals above
capacity for a stated minute, with a queue bound and a deadline he
sets: answered in time, answered late, refused, and the time to
recover after the burst; goals: no late answers; recovery within ten
seconds); `csrv-canary` (a canary share and the true error rates of
old and new: requests and minutes at Drukte's rate until the
difference is detected at a stated confidence, by calculation and by
a run on a fixed sequence; goal: the smallest share that detects a
doubling of errors within 30 minutes).
Calculations: utilisation from rate and service time; mean and 99th
percentile time in system for M/M/1 at stated rates; replicas for a
peak at a target utilisation with N + 1; requests needed to tell two
error rates apart; the wall time of a load test that sends a stated
count at a stated rate.
Next: operations.

## 5. operations.rs · `capstone.operations` · prefix `cops-` · "Operations: metrics, alerts, a failure drill"

Cover: what to measure: the four golden signals (latency, traffic,
errors, saturation: SRE book chapter 6) for the serving path, and
their counterparts for a pipeline (freshness, throughput, failed
batches, lag) and for a batch job (finished by the deadline or not,
duration, retries); **metrics as Prometheus defines them**: counter,
gauge and histogram, the text exposition format with a real sample
that follows the documentation exactly, `rate()` over a counter,
`histogram_quantile()` and what its linear interpolation within a
bucket does to a percentile (compute the error for stated buckets;
choose bucket bounds around the objective: 200 ms must be a bound);
why a mean of percentiles over replicas is meaningless and histograms
are summed instead; **the error budget**: an objective of 99.5 % over
30 days allows 0.5 % of requests to fail: with even traffic, 216
minutes of full outage (compute it, and Drukte's in requests); the
budget is spent by incidents AND by deliberate risk (releases,
drills), and when it is spent, changes stop (SRE book chapter 3);
**alerting on the burn rate** (Workbook chapter 5): burn rate 1
spends the budget exactly in the window; the multi-window,
multi-burn-rate rules as the chapter gives them (its table of rates,
long and short windows and budget consumed: copy the numbers from
the chapter and recompute each "budget consumed" yourself), why two
windows, and what pages against what makes a ticket; an alert is for
a person to act on: every page has a runbook line; **dashboards**:
one for each path, the objective drawn as a line on its indicator;
**the failure drill**: a planned experiment: a hypothesis ("if the
table writer stops for ten minutes, freshness breaks its objective,
serving does not, and no event is lost or doubled after it returns"),
the blast radius, the abort condition, the injection, what was
observed on the dashboards, the budget it spent, and what is changed
afterwards (the Principles of Chaos Engineering, principlesofchaos.org,
for the form; the SRE book chapter 15 for the blameless postmortem);
Drukte's drills as the worked example: stop the writer; kill a
training worker at 03:00; make the registry unreachable at 06:00;
kill a serving replica at peak; fill the disk of the log: for each,
which indicator moves, after how long, and which objective holds;
**the runbook** and the on-call view for a system one person runs:
what must wake him and what can wait for the morning.
Figures, for example: `cops-budget` (an objective and a window; a
list of incidents he adds, each with a duration and the share of
requests that failed: budget spent and left, as minutes and as
requests at Drukte's traffic, and the day it runs out at the current
rate; goals: spend exactly half; an incident that spends the whole
budget in under an hour); `cops-burn` (a 30-day trace of error
ratios with a fast outage, a slow leak and a blip, from a fixed
sequence; alert rules he switches on: a plain threshold, one window
with a burn rate, the two-window rules of the Workbook: when each
fires, how much budget was gone by then, and false pages; goals:
catch the leak before 10 % is spent with no page on the blip);
`cops-histogram` (latencies from a fixed sequence in buckets whose
bounds he picks from sets: the true 99th percentile against what
`histogram_quantile` would return, with the interpolation drawn;
goals: an estimate within 5 % of the truth; bounds for which the
objective's share "within 200 ms" is exact); `cops-drill` (Drukte as
five boxes with buffers and retries as the model states them; he
stops one box for a chosen time: each indicator over the next hour,
computed, with the budget spent on each objective and whether events
were lost or doubled; goals: a drill that breaks freshness and
nothing else; the longest writer outage that spends under 10 % of
the freshness budget).
Calculations: allowed failures of an objective in minutes and in
requests; the burn rate of a stated error ratio; time until a stated
rule fires at a stated error ratio; budget consumed by a stated
incident; the bucket-interpolated percentile for stated counts.
Next: the report.

## 6. report.rs · `capstone.report` · prefix `crep-` · "The report: what you measured and what you would change"

Cover: who reads it (someone who hires, for ten minutes, and maybe
an engineer for an hour) and so its order: the claim first; the
parts: what the system is and does (one diagram, the design
document's), the objectives and whether each was met (a table of
objective, measured value, how it was measured, met or not), the
measurements, the drill, what went wrong, what he would change, how
to repeat it; **a claim is a number with its conditions**: the
machine (model, cores, memory, storage, network), the versions, the
load (rate, mix, duration, open or closed loop), the warm-up, how
many runs, and the spread; a mean hides the tail: report
percentiles, and for a rate the interval over repeated runs (the tie
to the lesson on measuring of "Performance engineering": read it and
use its words); **is a difference real**: two variants each run n
times: when their intervals overlap, more runs or a smaller claim;
how n falls out of the spread and the difference one wants to see
(computed with stated numbers; the rule is rough: say so);
**graphs that do not mislead**: an axis that starts at zero or says
that it does not, a logarithmic axis that says so, units on both
axes, the points and not only a line, the same scale when two graphs
are compared, speed-up drawn against the ideal line and with the
baseline's absolute time stated (McSherry and others, "Scalability!
But at what COST?", HotOS 2015: a laptop against clusters: read it
and state its point exactly); **baselines**: the system against the
simplest thing that could work (one process and one file; for the
forecast, last week's value), with the result reported also when the
simple thing wins; **negative results and limits** stated plainly:
what was not measured, what was measured on three laptops and would
not hold on three hundred machines, and why; **"what I would
change"** as the section that shows judgement: ordered by what the
measurements say costs most; **repeatability**: one command that
builds, one that runs the load and writes the numbers the report
quotes, the raw results kept in the repository, and a README a
stranger can follow in fifteen minutes; **honesty rules** carried
over from this whole course: quote only what was run; say what was
not run; a number from a model is called a model; **the rubric** the
build is marked against, so that he can mark his own report before
anyone else does.
Figures, for example: `crep-runs` (two variants of a system, each
with a true mean and a spread he sets; a slider of runs drawn from a
fixed sequence: each variant's mean and interval and whether they
are separated; goals: the fewest runs that separate a 5 % difference
at the stated spread; a case where 3 runs "show" a difference that
30 runs remove); `crep-axis` (one set of measurements drawn with the
axis from zero, cut, and logarithmic, by a pick: the ratio of the
bars' heights against the ratio of the numbers; goal: the view in
which a 4 % improvement looks like a doubling, and then the honest
one); `crep-tail` (three latency distributions with the same mean,
from fixed sequences: mean, median, 99th percentile and the share
over the objective for each; goal: find the one that breaks the
objective although its mean is the lowest); `crep-claims` (the
report's claims as cards and the measurements as cards with their
conditions; he attaches evidence to claims: the figure marks each
claim as supported, as supported under narrower conditions than
stated, or as unsupported; goal: a report with no unsupported claim,
reached by narrowing two claims and not by deleting them).
Calculations: an interval from a mean, a spread and n runs; runs
needed to separate a stated difference; the ratio a cut axis shows;
the share of requests over the objective from a stated distribution;
speed-up and its absolute cost against a one-machine baseline.
Next: the lab, a failure drill at a terminal.

## Lab. lab.rs · `capstone.lab` · "A failure drill at a terminal"

(Follow `brief-lab-data.md`; where it names a base commit, use the one
your prompt names.) Material: `learn/labs/capstone/`: a small crate
with no dependencies, outside the workspace, with its own
`Cargo.lock`, of short programs he reads first:

- `serve`: an HTTP/1.1 server on `127.0.0.1:<port>` with a fixed pool
  of worker threads and a bounded queue, that answers
  `/forecast?station=…&hour=…` from a small table after a service
  time drawn from a seeded generator (a stated distribution: the
  lab's choice), refuses with 503 when the queue is full, exposes
  `/metrics` in the Prometheus text format (a request counter by
  status, a latency histogram whose bounds include 0.2 s) and takes a
  fault on a local control path (`/fault?kind=slow|error|stop&seconds=…`)
  that ends by itself;
- `load`: an open-loop load generator: a rate, a duration and a seed;
  it sends at the scheduled times whether or not answers have come,
  and prints counts by status and the 50th, 90th, 99th percentile and
  maximum measured from each request's SCHEDULED time; a flag
  `--closed` makes it wait for each answer, to show the difference;
- `budget`: reads two scrapes of `/metrics` and an objective and
  prints the indicator, the budget spent and the burn rate.

Everything runs on 127.0.0.1, for seconds, under 100 MB, on his Mac
and on the server alike; run every step here and quote this server's
output as this server's. Steps: (1) read the programs; (2) start
`serve`, fetch one forecast and `/metrics` with `curl`, and name each
metric's type; (3) measure one replica: predict its capacity from
the mean service time and the worker count, then run `load` at 25 %,
50 %, 75 % and 90 % of it and read the percentiles: a question on
why the 99th percentile climbs before the mean does; (4) the same
run with `--closed`: predict what the tester will report at an
overload and why it is wrong; (5) overload: 120 % for ten seconds:
what is refused, what is answered late, and the queue bound's part;
(6) the objective: 99 % within 200 ms: compute the budget for the
run's request count before the drill; (7) the drill: write the
hypothesis first (a task with a template), inject `slow` for a
stated time under a steady load, and scrape `/metrics` before and
after; (8) `budget` on the two scrapes: budget spent and burn rate,
predicted first from the fault's length; (9) would the Workbook's
fast-burn rule have paged: by arithmetic; (10) a second drill of his
choice (`error` or `stop`) with its record written; (11) the drill's
write-up as the build's report wants it. Questions ask for reasons
and for numbers that follow from stated inputs, never for his
timings.
Next: the build.

## Build. build.rs · "A data and training platform, end to end"

(Follow `brief-build-data.md` where it fits; base commit from your
prompt. This build differs from the others: it has no fixed answer,
so it is a specification with a rubric, plus a skeleton of contracts
that can be tested.) Starter `learn/builds/platform/`, reference
`learn/builds/.reference/platform/`, build id `platform`. Standard
library only, no `unsafe`.

What the learner builds in the end is HIS system: his own builds of
stages two to four joined into one platform that runs across his
machines (the log of "A log like Kafka's, and a stream processor on
it", the table of "A transaction log with time travel", scans by "A
small vectorised query engine" and "A columnar file reader", work
spread as in "A mini map-reduce with a real shuffle" and "A heat
solver with a scaling study", training as in "Data-parallel
training, by hand and then with DDP", an answer path as in "A
batching inference server", run on "A cluster on your own laptops,
and a backfill simulator" and watched as in "Provision, monitor,
break, repair": all by their titles in `map.rs`; stages three and
four and the lakehouse build are not on this branch, and the README
says so). What the starter gives him is the SEAMS: a crate
`platform` with

- the interfaces between the parts as traits, fully documented:
  an event log (append, read from an offset, end offset), a table
  (commit a batch of rows with a writer id and a sequence number so
  that a repeated commit adds nothing; a snapshot at a version; a
  scan of a snapshot with an event-time range; the version history),
  a trainer (fit from a snapshot scan, in parts that merge), a
  registry (publish a model with its lineage atomically; the newest;
  one by version), a server core (answer a request with a model, with
  a deadline and a bounded queue, saying which version answered), and
  metrics (counters and a histogram in the Prometheus text format,
  and an indicator, budget and burn rate computed from them);
- the record types of the worked example (a check-in event, a
  forecast request and answer, a model of sums and counts for each
  station and hour of the week, a lineage record) with the one
  function for "hour of the week" that training and serving share;
- **contract tests** written against the traits, generic over the
  implementation, so that the same tests run on the starter's simple
  in-memory or one-directory implementations (which he writes in the
  first milestones: every body a `todo!`) and later on adapters
  around his own builds;
- a fault-injecting wrapper for each trait, given in the starter and
  marked as given (fail the nth call, fail after the effect but
  before the answer, delay), which the drill tests use.

Milestones with tests (about seven): 1. the event log's contract;
2. the table's contract: idempotent commits and snapshots that do
not move; 3. the ingest loop: from the log to the table, effectively
once under every crash point the wrapper can inject (the test tries
them all); 4. training in parts: the merged model equals the
one-part model for every split, a retried part is not counted twice,
and the lineage names the snapshot; 5. the registry and the gate:
atomic publication, a worse model refused against the baseline; 6.
the server core: answers with the version, deadlines, refusal when
the queue is full, the old model served when the registry fails; 7.
metrics and the budget: the exposition format, the indicator, and
the burn-rate arithmetic of lesson 5; 8. the drill, end to end in one
process: events in, a fault in each part in turn, and the
invariants after recovery (no event lost or doubled, a model
published or the old one kept, every request answered, refused or
timed out and counted).

Milestones WITHOUT tests, marked against the rubric (the page and
the README list them as such): the design document (lesson 1's
parts); an adapter around at least two of his own earlier builds
that passes the contract tests; the platform running across at least
two machines; the four objectives measured as the measurement plan
says; one failure drill on the running system with its record; the
report (lesson 6's parts). The README holds the **rubric**: for each
of these, what "missing", "adequate" and "strong" look like, in a
form he can mark himself.

The reference implements the tested milestones honestly and simply
(in memory and in one directory); it does NOT contain the untested
ones, and says so. Measures (he predicts first): end-to-end
freshness at the 99th percentile; serving latency at the 99th
percentile at the stated peak; training time against workers (the
efficiency at his largest count); budget spent by his drill. The
course's `mod.rs` calls the build "A data and training platform, end
to end"; keep the title.
