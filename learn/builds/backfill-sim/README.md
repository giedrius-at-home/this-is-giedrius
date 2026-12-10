# backfill-sim

A simulator of a batch scheduler, in the manner of Slurm's `sched/backfill`
with `priority/multifactor`: jobs arrive from a trace, wait in a queue
ordered by a priority, and start on the nodes of a cluster by one of four
policies. You write it in Rust with the standard library only, milestone by
milestone, and the tests in `tests/` grade it on any machine, with no
cluster. It was built and tested with Rust 1.99.1; the let chains need 1.88
or later.

Everything Slurm in this file is read in the documentation of Slurm 26.11
(`slurm.conf`, `sched_config`, `priority_multifactor`, `fair_tree`,
`classic_fair_share`, `reservations`, `squeue`) or, where it says so, in
its source at tag `slurm-26-11-0-1`. The simulator follows those rules as
this file states them. It is not Slurm, and nothing here claims that its
decisions are the ones Slurm would make; the only comparison with Slurm is
the optional last step, on your own cluster.

## How to start

```bash
cargo test --test m1_trace
```

Every test fails at first, each at the `todo!()` of a function you have yet
to write. `src/` holds the whole interface with its documentation. Five
modules are finished and marked `//! GIVEN` at the top: `rng` (a seeded
generator), `model` (jobs, nodes, partitions, reservations), `config` (the
settings, with Slurm's defaults), `workload` (a workload generator and an
SWF writer) and `dates` (seconds as a calendar date). So is `src/main.rs`,
the program. Read them, and do not change them.

## The milestones

| # | Command | What you write |
|---|---|---|
| 1 | `cargo test --test m1_trace` | `swf`: the Standard Workload Format reader; `event`: the event queue; `sim`: the simulator with first come, first served |
| 2 | `cargo test --test m2_resources` | `cluster`: cores, memory and GPUs on shared nodes, partitions, limits, `TIMEOUT`, refusals |
| 3 | `cargo test --test m3_profile` | `profile`: the availability profile |
| 4 | `cargo test --test m4_easy` | EASY backfill, in `sim` |
| 5 | `cargo test --test m5_conservative` | conservative backfill and Slurm's replanning; `bf_window`, `bf_resolution`, `bf_max_job_test`, `bf_interval` |
| 6 | `cargo test --test m6_priority` | `priority`: the multifactor priority, decayed usage, classic fair share and Fair Tree |
| 7 | `cargo test --test m7_reservations` | advance reservations, in `sim` |
| 8 | `cargo test --test m8_measures` | `metrics` and `squeue`: the measures and the plan as `squeue --start` prints it |

A milestone is done when its command passes and every earlier one still
does. `cargo test` runs them all, in well under a minute.

## The rules the simulator keeps

**Time** is a whole number of seconds (`Time = u64`), counted from 0 at the
start of a trace. Nothing reads a clock, so a month of a cluster runs in a
fraction of a second and the same trace gives the same decisions on every
machine.

**Intervals are half-open.** A job that starts at `s` and ends at `e` holds
its nodes over `[s, e)`: a node is free in the very second its job ends,
and a job may start in the second another one's reservation begins.

**One instant at a time.** At each instant the simulator handles every
event of that second (jobs that end, then wakes, then jobs that arrive),
then the fair-share charge and decay if the second is a multiple of
`PriorityCalcPeriod`, then one scheduling pass if a job waits and an event
happened or the second is a multiple of `bf_interval`.

**Every tie is broken, and the tests check each:**

- events in one second: ends before wakes before arrivals, then by job id;
- the queue: jobs that ask for an advance reservation first, then the
  higher priority, then the earlier submit time, then the lower job id
  (the order of the `priority_multifactor` page's list, without preemption
  and `PriorityTier`);
- nodes: a job takes the lowest-numbered nodes that fit, whatever order
  the partition lists them in;
- a job's earliest start: the earliest of now, every end in the profile and
  every reservation's end; nothing in between can be earlier.

**A running job is planned to the end of its limit.** The profile holds it
until start + limit, not now + limit, and not its real end, which no
scheduler knows. A job whose run is longer than its limit is ended at the
limit as `TIMEOUT` (`OverTimeLimit` is 0 by default); a run equal to its
limit completes.

**The four policies.**

- `fcfs`: first come, first served. A job that does not fit now closes its
  partition for the rest of the pass, as Slurm's main scheduler does.
- `easy`: the first job of each partition that cannot start gets a
  reservation; no other job does, and a lower job starts now if it fits and
  delays no reservation. In Slurm, `bf_job_part_count_reserve=1` asks for
  this: reserve resources "for the specified count of highest priority jobs
  in each partition". The head job's reservation names its nodes, as
  Slurm's does; Lifka's EASY counts nodes, so a long job may take any free
  node as long as enough are left at the shadow time. A job the
  literature's EASY would start can therefore wait here.
- `conservative`: every job tested gets a reservation, and keeps it from
  pass to pass; a pass may move a reservation sooner, never later. A job
  that holds a reservation is tested at every pass even when it is further
  down the queue than `bf_max_job_test`, so that its reservation is never
  left stale. No job starts later than the first reservation it was given;
  tests check it.
- `replan`: every job tested gets a reservation, made afresh at every pass,
  as Slurm's backfill does with its defaults (`bf_job_part_count_reserve=0`:
  "reserve resources for any pending job"). When a job ends early, a
  reservation can move later: the lesson's figure `bf-early` shows it, and
  a test does too.

**The four settings,** from `SchedulerParameters` in `slurm.conf`, with
26.11's defaults:

- `bf_window=1440` (minutes): a job whose earliest start is more than this
  ahead gets no reservation. `slurm.conf`: "A value at least as long as
  the highest allowed time limit is generally advisable to prevent job
  starvation"; a test shows a job starving when it is shorter.
- `bf_resolution=60` (seconds): "the resolution of data maintained about
  when jobs begin and end". The end of every window, `start + limit`, is
  rounded up to a multiple of it, counted from 0. The source rounds a slot's
  start down and its end up (`_set_slot_time` in `backfill.c`); the
  simulator rounds only ends, and its starts are always the profile's own
  times.
- `bf_max_job_test=500`: the jobs a pass tests, from the top of the queue
  ("The maximum number of jobs to attempt backfill scheduling for (i.e.
  the queue depth)"), and under `conservative` also every job further down
  that holds a reservation. (`sched_config` still says 100; `slurm.conf`
  says 500. The simulator takes `slurm.conf`'s.)
- `bf_interval=30` (seconds): the cadence of passes while jobs wait.

**Priority.** `priority/multifactor` with the age, fair-share, job-size and
partition terms, weights in `PriorityWeight*` (each 0 by default, which
makes every priority 1 and the queue first in, first out). Age is the wait
over `PriorityMaxAge` (7 days), capped at 1; job size is the mean of the
job's share of the nodes and of the cores; partition is its
`PriorityJobFactor` over the largest. The sum is cut to a whole number and
raised to 1 if below it. Usage is in core-seconds and, every
`PriorityCalcPeriod` (5 minutes), each association's usage becomes (its
usage + what it used since the last period) × 0.5^(period /
`PriorityDecayHalfLife`), with a half-life of 7 days: by elapsed time, not
by the number of events. (The source decays by a per-second factor of
(1 − 0.693 / half-life); the two agree to a fraction of a per cent over two
half-lives, as *Priority, fair share and backfill* shows.)

**Fair share** comes two ways, for a tree of two levels, accounts and
their users: the classic factor 2^(−UE / S) of `classic_fair_share`, with
the effective usage UE of its two-level formula; and Fair Tree, the
default, which ranks: every account and user gets LF = S / U, and siblings
are sorted by it; `fair_tree.html` says "Sibling accounts with the same
Level Fairshare have their children lists merged before descending", and
the simulator does that. The source at tag `slurm-26-11-0-1` does not:
`_count_tied_accounts` stops at the first account (`if (!next_assoc->user)
break;`), so nothing is merged, and a tied account's first user instead
shares the rank of the previous account's last user. A user's factor is
its rank over the number of user associations. Users with equal LF share a
rank, and the next user gets the rank it would have had without them (3,
3, 1), as `_calc_tree_fs` does.

**Advance reservations.** A window on a set of nodes, for named accounts
or for no one (maintenance). Other jobs may not use the nodes in the
window, so a job that cannot end before it waits ("As the reservation time
approaches, only jobs that can complete by the reservation time will be
initiated"). A job that names the reservation runs only on its nodes, not
before its start, and only if it can end inside it ("The job must be
contained completely within the named reservation"). Reservations may not
overlap, and one may not take a node a running job may still hold ("By
default, only resources which are not expected to have a running job at
the start time can be reserved").

## Where it is simpler than Slurm

- **One pass, not two loops.** Slurm runs its main scheduler at events and
  its backfill scheduler every `bf_interval`, independently, and the
  backfill loop gives up its locks and resumes (`bf_continue`,
  `bf_yield_interval`). The simulator runs one pass of one policy at each
  instant.
- **No topology, no preemption, no QOS, no job arrays, no dependencies, no
  heterogeneous jobs, no licences.** The association, QOS, TRES, site and
  nice terms of the priority are 0.
- **One time limit, the job's.** No `--time-min`, no `OverTimeLimit`, and a
  job's run time is known in advance to the simulator (not to the
  scheduler, which plans with the limit).
- **A job's limit over `MaxTime` is refused at submission**, as
  `EnforcePartLimits=ALL` would. 26.11's default, `NO`, accepts it and leaves
  it pending for good with the reason `PartitionTimeLimit`. A partition
  without `MaxTime` and `DefaultTime` gives 365 days for `UNLIMITED`.
- **Shared nodes, counted three ways.** Cores, memory in MiB and GPUs, as
  `select/cons_tres` with `CR_Core_Memory` counts them, or whole nodes in an
  exclusive partition. No sockets, threads, GPU types or binding.
  `sched_config` says the backfill scheduler "reserves whole nodes"; the
  simulator reserves what a job asks for on each node.
- **Fair share of two levels,** accounts and users, no sub-accounts;
  `FairShareDampeningFactor` 1; usage charged to the running jobs at each
  period, and a job's last part, from the last period to its end, charged
  when it ends (as Slurm does only when `AccountingStorageEnforce` includes
  `limits`; without it that part is never charged); the period's new usage
  decayed like the old (the source decays each job's new usage over its
  own seconds since the last period).
- **Reservations may not overlap and may not take a node a running job may
  still hold:** Slurm's default. Its `OVERLAP` and `MAINT` flags, which let
  a reservation overlap others, and `IGNORE_JOBS`, which lets it take nodes
  running jobs may still hold, are not modelled. A job whose limit is
  longer than its reservation is refused at submission, the simulator's
  choice.
- **Reservation windows are widened to `bf_resolution`** for the backfill
  policies (start down, end up). That is the simulator's choice; in the
  26.11 source the rounding at that place applies to licence reservations.
- **`squeue --start` from the simulator's plan.** The reason column is the
  simulator's rule: `(Resources)` for the first waiting job of each
  partition, `(Priority)` for the others.

## How the tests are written

Each test file is a milestone. The numbers they assert are worked out in
the comment beside them, most from the lessons: the chart of figure
`bf-chart` in *Priority, fair share and backfill* (J1 at minute 150, J2 and
J4 at 270, J3 at 90; J5 backfills under EASY with any limit from 91 to 150
minutes and not one second more), the sixteen-node question (210 minutes),
the priorities 2698 and 5043, the decay of 10 000 to 2 500 in two
half-lives, and the nodes `c1` and `g1` of *Resources: cores, memory, GPUs,
cgroups* (16 feature tasks at once and 64 idle cores; the fine-tune
stranded by memory). Properties are checked on seeded random workloads:
no node is ever given more than it has (worked out from the records alone,
not from your profile), no job runs past its limit, no reservation overlaps
another, and under conservative backfill no job starts after its first
reservation, also when later arrivals push it further down the queue than
`bf_max_job_test`. Traces are written by hand or by the generator; no extract of
a real log is shipped.

## The program

```bash
cargo build --release && alias backfill-sim=target/release/backfill-sim
```

```bash
backfill-sim gen --seed 42 > seed42.swf
backfill-sim run --trace seed42.swf --policy easy
backfill-sim run --trace seed42.swf --policy replan --start-at 86400 --origin 1796893200
```

`gen` writes a workload as SWF. `run` reads a trace onto a uniform cluster
(32 nodes of 64 cores unless `--nodes` and `--cores` say otherwise; a
record's processors become whole nodes and cores per node), runs it under
`--policy fcfs|easy|conservative|replan` and prints a summary; with
`--start-at` it first prints the plan at that second in the shape of
`squeue --start`, with the second 0 at the Unix time `--origin`. `measure`
and `share` take the measurements below.

## What to measure

Predict each number before you run it, and write the prediction down. The
course's numbers below are from the reference solution, run on one of the
course's laptops; the simulator reads no clock, so the same build gives
the same numbers on any machine.

**The policies on a generated workload.** Seed 42, 2 000 jobs on 32 nodes of
64 cores, a mean gap of 40 minutes; passes at events only (`bf_interval=0`),
`bf_resolution=60`, `bf_window=1440`, `bf_max_job_test=500`; the time limits
as the generator gives them, equal to the run times ("honest"), and doubled:

```bash
backfill-sim measure --seed 42 --jobs 2000
```

```text
the jobs offer 78.9% of the cores' time from the first submission to the last
  limits        policy  mean wait s  mean bsld  utilisation  makespan s
  honest          fcfs       262772     144.71        74.0%     5145544
  honest          easy        15515       7.16        76.9%     4949953
  honest  conservative        15785       7.68        76.9%     4949953
  honest        replan        15488       7.34        76.9%     4949953
   given          fcfs       257441     142.26        74.0%     5135295
   given          easy        15927       8.19        76.4%     4974645
   given  conservative        18372       8.02        76.3%     4978665
   given        replan        18160       8.61        76.1%     4993907
 doubled          fcfs       262772     144.71        74.0%     5145544
 doubled          easy        16748       9.53        77.4%     4919052
 doubled  conservative        17349       9.25        77.4%     4919052
 doubled        replan        16908       9.17        77.4%     4919052
```

Mean waits in seconds. The workload offers 79% of the cores; FCFS fills
only 74%, so its queue grows to the end of the trace, and its mean wait
depends on the trace's length: 254 328 s at 1 000 jobs, 426 776 s at 4 000
(seed 42, honest limits). Every backfill policy waits about four to five
hours.

The order among EASY, conservative and replan is not a result: the three
differ by a few per cent, within the run-to-run variation of a seed, and
the order flips from seed to seed, while one policy's wait varies by up to
twice from one seed to another. Honest limits, mean wait in seconds:

```text
  seed      fcfs   easy  conservative  replan
    42    262772  15515         15785   15488
    43    182139  16917         16152   16774
    44    134840  13649         13803   13482
    45    373226  29186         29190   28905
```

Doubled limits are not uniformly worse than the given ones: at seed 44,
EASY and conservative wait less with doubled limits (13 330 s and
13 104 s) than with the given ones (14 124 s and 14 762 s). FCFS gives the
same numbers with honest and doubled limits: it never plans, so limits
matter to it only through the jobs they cut short (the generator's 5% that
run 10 minutes past their limit end at it when the limits are as given,
and not when they are honest or doubled).

**The policies on a real log.** The Parallel Workloads Archive
(<https://www.cs.huji.ac.il/labs/parallel/workload/>) holds logs of real
machines in SWF. Its pages state no licence for redistribution, so none is
in this repository: download one yourself. The cleaned log of the KTH IBM
SP2 (28 476 jobs on 100 processors, about 0.41 MB compressed; the file's
header says `StartTime: Mon Sep 23 14:00:31 CEST 1996` and `EndTime: Fri
Aug 29 10:55:01 CEST 1997`), from the archive's table of logs, is small
enough:

```bash
curl -O https://www.cs.huji.ac.il/labs/parallel/workload/l_kth_sp2/KTH-SP2-1996-2.1-cln.swf.gz
gunzip KTH-SP2-1996-2.1-cln.swf.gz
sha256sum KTH-SP2-1996-2.1-cln.swf
# fba36494c4e4257f72182e8b629ebb0bcb054b3b82851ef957445bd627adcc87
for p in fcfs easy conservative replan; do
  backfill-sim run --trace KTH-SP2-1996-2.1-cln.swf --nodes 100 --cores 1 --policy $p --interval 0
done
```

The course's run, with the cleaned log as downloaded on 10 December 2026
(the `sha256sum` above):

```text
        policy  mean wait s  max wait s  mean bsld  utilisation
          fcfs       353943      946685    6825.67        69.7%
          easy         6555      246927      82.94        69.7%
  conservative         7300      542041      84.18        69.7%
        replan         7976      258960      94.54        69.7%
```

Of the 28 476 records, one is skipped: job 27313, whose processors are -1
(unknown) in the cleaned file; the archive's page for the log says it "was
recorded as having requested and used 0 processors". 475 end at their
limit as `TIMEOUT`: the page says "475 jobs got more runtime than they
requested", and the simulator cuts them at the limit. The KTH machine
itself ran EASY, and the log's own recorded waits average about 15 300 s,
above the simulated EASY's, because the real machine was not 100 nodes all
year ("the actual number of nodes available has fluctuated", says the
page) and its limits changed with the time of day, neither of which the
simulator models.

The archive asks you to name the exact file you used, to refer to its page
as the source, and to cite its paper, "Experience with using the Parallel
Workloads Archive" (J. Parallel & Distributed Comput. 74(10), pp.
2967-2982, October 2014). The log's header names Lars Malinowsky under
`Acknowledge:`, and its page says "If you use this log in your work,
please use a similar acknowledgment" to its own: "The workload log from the
KTH SP2 was graciously provided by Lars Malinowsky".

**The share of a month.** Two accounts with equal shares; `g1` offers twice
the work of `g2`, about 0.8 and 0.4 of what 16 nodes of 64 cores can do,
for 30 days, under `replan`; Fair Tree, with an age weight of 1 000,
without and with a fair-share weight of 10 000; at half-lives of 7 days (the default) and 1 day:

```bash
backfill-sim share --half-life-days 7
backfill-sim share --half-life-days 1
```

```text
1305 jobs over 30 days on 16 nodes of 64 cores: g1 offers twice g2's work; shares 50/50; Fair Tree
half-life 7 d, no fair share: g1 68.6%, g2 31.4% of the core-seconds used; the cores 95.3% busy
half-life 7 d, fair share: g1 54.0%, g2 46.0% of the core-seconds used; the cores 90.1% busy
half-life 1 d, no fair share: g1 68.6%, g2 31.4% of the core-seconds used; the cores 95.3% busy
half-life 1 d, fair share: g1 56.1%, g2 43.9% of the core-seconds used; the cores 90.3% busy
```

Fair share cannot give `g2` more than it asks for, so `g1` keeps more than
half; the shorter half-life forgets `g1`'s use sooner and lets it back
ahead more often; and the fair-share order costs 5 points of utilisation
in this run.

**Bounded slowdown** is max(1, (wait + run) / max(run, 10 s)): slowdown
with run times under 10 s counted as 10 s, so that a job of a second that
waited a minute does not swamp the mean. The name and idea are from
Feitelson, Rudolph, Schwiegelshohn, Sevcik and Wong, "Theory and practice
in parallel job scheduling" (JSSPP 1997, LNCS 1291); the form with
max(…, 1) and the 10 s threshold are from Feitelson, "Metrics for parallel
job scheduling and their convergence" (JSSPP 2001, LNCS 2221), which tried
10 s, 1 min and 10 min, and 10 s is the threshold Mu'alem and Feitelson
used (IEEE TPDS 12(6), 2001).

## Optional: your own cluster (NOT RUN)

This step was not run for the course: the reference was written with no
access to the lab's laptops and no Slurm. It is where the cluster of the
build's title meets the simulator, and it is yours to do.

1. Make a small trace with the generator, say 20 jobs of `sleep`, each job
   asking for whole nodes of your cluster, with limits as the trace gives
   them and the run time as the `sleep`.
2. Set your cluster's `SchedulerParameters` and `PriorityWeight*` to what
   you will give the simulator, and keep a copy of the old `slurm.conf`.
3. Submit the jobs with `sbatch` at the trace's times, ask `sbatch
   --test-only` for one more, and take `squeue --start` a few times.
4. Run the same trace with `backfill-sim run --start-at` at the same
   seconds and set the two tables side by side.

They will differ, and the reasons are known: Slurm's main and backfill
loops run independently, and a pass starts at a phase of `bf_interval` the
simulator does not know; `bf_resolution` rounds starts as well as ends;
`bf_continue` and `bf_yield_interval` cut a pass in pieces; job arrays are
planned as one job until they split; real `sleep` jobs end a second or two
after their run time; and the main scheduler may start a job between
backfill passes. Write down which of these explains each difference you
see.

## The write-up

When all eight pass, write this file again for a stranger: what the
simulator does and what it leaves out, the table of your predictions beside
the measured numbers (and the machine, though the numbers should not
depend on it), what honest limits did to the waits and why, and, if you did
the last step, the two tables side by side and the reason for each
difference.
