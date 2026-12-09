//! Lesson 2: priority, fair share and backfill.
//!
//! Its figures: the multifactor sum of five jobs with weights to set; two
//! groups' decayed usage over four weeks with the half-life to set, and
//! their fair-share factors by the classic formula and by Fair Tree; a
//! backfill pass over eight nodes, played job by job, with reservations
//! for the top job only (EASY) or for every job (Slurm's default); and the
//! same queue played over time while running jobs end before their limits.
//!
//! The rules are Slurm 26.11's: `slurm.conf.html`,
//! `priority_multifactor.html`, `classic_fair_share.html`, `fair_tree.html`
//! and `sched_config.html` as served for 26.11 on 9 December 2026, and the
//! source at tag `slurm-26-11-0-1` (`src/plugins/sched/backfill/backfill.c`
//! and `src/plugins/priority/multifactor/priority_multifactor.c`). No Slurm
//! runs on this machine; the figures run the documented rules as models.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![backfill()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "bf-factors" => Box::new(Factors::new(spec)),
        "bf-share" => Box::new(Share::new(spec)),
        "bf-chart" => Box::new(Chart::new(spec)),
        "bf-early" => Box::new(Early::new(spec)),
        _ => return None,
    })
}

// The numbers of the text.

/// Usage left after `days` with a half-life of `half` days, as Slurm's
/// source decays it: a factor of 1 − 0.693/half-life a second, raised to
/// the seconds elapsed.
fn decayed_by_source(usage: f64, days: f64, half: f64) -> f64 {
    let half_s = half * 86_400.0;
    usage * (1.0 - 0.693 / half_s).powf(days * 86_400.0)
}

/// The same, as the documentation says it: half of it each half-life.
fn decayed(usage: f64, days: f64, half: f64) -> f64 {
    usage * 0.5_f64.powf(days / half)
}

/// The classic fair-share factor, 2^(−U/S).
fn classic(usage: f64, shares: f64) -> f64 {
    2.0_f64.powf(-usage / shares)
}

/// Jobs a backfill pass gives no expected start: those past
/// `bf_max_job_test`.
fn untested(pending: u32, max_test: u32) -> u32 {
    pending.saturating_sub(max_test)
}

/// The head job of the question: 16 nodes, three running jobs (first
/// node, nodes, minutes to the end of the limit) and one idle node.
fn head_start() -> u32 {
    let mut grid: Grid = vec![Vec::new(); 16];
    for (first, count, end) in [(0, 6, 80), (6, 4, 120), (10, 5, 210)] {
        for row in grid.iter_mut().skip(first).take(count) {
            row.push((0, end));
        }
    }
    earliest(
        &grid,
        Ask {
            nodes: 12,
            limit: 240,
        },
        0,
    )
    .map_or(u32::MAX, |(t, _)| t)
}

#[allow(clippy::too_many_lines)]
fn backfill() -> Lesson {
    let sweep = Factors::priority_with(&[1000, 5000, 1000, 0], 1);
    let fine = Factors::priority_with(&[1000, 5000, 1000, 0], 0);
    let left = decayed(10_000.0, 14.0, 7.0);
    let left_src = decayed_by_source(10_000.0, 14.0, 7.0);
    let head = head_start();
    let skipped = untested(1200, 500);
    let (u7, _) = Share::u_mob(7.0, 14);
    let f_mob = classic(u7, 0.5);
    let f_vis = classic(1.0 - u7, 0.5);
    let level7 = Share::level_day(7.0).unwrap_or(0);
    let level14 = Share::level_day(14.0).unwrap_or(0);
    Lesson::new("schedulers", "backfill", "Priority, fair share and backfill", 30)
        .summary("Compute a job's priority from Slurm's weights and factors, follow a group's fair share as its usage decays, and play a backfill pass to say whether a job starts now, when the job at the head of the queue will start, and why an honest time limit starts sooner.")
        .text(
            r#"
*A job, a queue, a partition* ended with a job pending and a reason beside it: `Priority` (someone is ahead of you) or `Resources` (you are first, and the machine is full). This lesson is about the two questions behind those words. Who is ahead of you, and why? And when the machine is full, what can still start?

The answers come in three parts. A **priority** puts the queue in order: a number for each job, a weighted sum of a few factors. **Fair share**, one of those factors, lowers the priority of a group that has used more than its share of the machine lately. And **backfill** lets small jobs jump the queue into the holes the big ones leave, on one condition: they must not delay the start of any job ahead of them.

Everything here is Slurm 26.11, the release this course pins: its documentation (`slurm.conf`, `priority_multifactor`, `fair_tree`, `sched_config`) and, where the documentation is silent or disagrees with itself, its source at tag `slurm-26-11-0-1`. No Slurm runs on this machine, so every Slurm command is marked **not run**; the figures run the documented rules as small models and say which of their numbers are their own. The running example is the team at a Dutch university with a Snellius allocation, shared by two groups, `mobility` (the nightly feature builds over `trips`, the sweeps) and `vision` (the weekly fine-tune on 4 GPUs).
"#,
        )
        .text(
            r#"
**The sum.** With `PriorityType=priority/multifactor`, the default, a job's priority is this, exactly as `priority_multifactor.html` writes it:

```
Job_priority =
    site_factor +
    (PriorityWeightAge) * (age_factor) +
    (PriorityWeightAssoc) * (assoc_factor) +
    (PriorityWeightFairshare) * (fair-share_factor) +
    (PriorityWeightJobSize) * (job_size_factor) +
    (PriorityWeightPartition) * (priority_job_factor) +
    (PriorityWeightQOS) * (QOS_factor) +
    SUM(TRES_weight_cpu * TRES_factor_cpu,
        TRES_weight_<type> * TRES_factor_<type>,
        ...)
    - nice_factor
```

Each factor is a number from 0.0 to 1.0; each weight an unsigned 32-bit integer; the result an integer from 0 to 4 294 967 295. The factors you meet first:

- **age**: the time the job has been eligible, over `PriorityMaxAge` (7 days by default), capped at 1. The source computes `diff / max_age`: a job that has waited 30 hours has 30/168 = 0.179.
- **fair share**: the group's share of the machine against what it used lately; the next steps.
- **job size**: with `PriorityFavorSmall=NO`, the default, the source takes the mean of the job's fraction of the nodes and its fraction of the CPUs. A job of 1 node and 16 cores on 32 nodes of 64 cores gets (1/32 + 16/2048)/2 = 0.0195. Small jobs get tiny size factors.
- **partition**, **QOS**, **association**: an integer the administrator gives each one, divided by the largest of its kind. `PriorityJobFactor` is the partition's; it is not `PriorityTier`, which sorts partitions before priority is looked at at all.
- **nice**: subtracted; `--nice=100` lowers your job, and only an administrator may give a negative one.

Every `PriorityWeight*` defaults to 0. Then the sum is 0 for every job, and the source raises anything under 1 to 1 ("Priority 0 is reserved for held jobs"): every job has priority 1. The documentation lists the order the scheduler looks at jobs in: jobs that can preempt, jobs with an advanced reservation, partition `PriorityTier`, priority, submit time, job ID. With equal priorities, submit time decides: an unconfigured cluster is first in, first out.
"#,
        )
        .figure(
            fig("bf-factors"),
            "Five jobs of the two groups, in queue order, on the model's cluster of 32 nodes of 64 cores. The sliders set four weights; the association, QOS, TRES and site terms are 0 and so is nice. Each bar is a job's priority in its four parts, and the number is the priority, cut to a whole number as the source does. The factors follow the rules above from the model's own numbers: `PriorityMaxAge` 7 days; partitions `cpu`, `gpu` and `interactive` with `PriorityJobFactor` 1, 2 and 4; fair-share factors 1.0 for `vision` and 0.5 for `mobility`, as Fair Tree gives them when each group has one user and there are no other users on the cluster, which the steps below explain.",
        )
        .goal(
            "passft",
            "As it starts, a sweep trial of `mobility` is ahead of the 4-GPU fine-tune of `vision`: the trial has waited 30 hours and the fine-tune 2. Set the weights so that the fine-tune goes first.",
            fig("bf-factors"),
            "passes=1",
            "The fastest way is the fair-share weight. At `PriorityWeightAge=1000` the trial's age is worth 1000 × 30/168 = 178.6 and the fine-tune's 1000 × 2/168 = 11.9: the trial leads by 166.7. Fair share gives `vision` 0.5 more than `mobility`, so a weight of 500 adds 250 to that difference the other way, and the fine-tune passes (1011 to 928).
\nThe tempting lever is job size, since the fine-tune is four times the trial's cores. But both are one node of 32, and the size factor is the mean of the node and CPU fractions: 0.03125 against 0.0195, a gap of 0.0117. At an age weight of 1000 it would take a size weight over 14 000 to beat the age gap (the slider stops at 10 000). Halve the age weight and 7 500 does it: size can only win once age counts for less. Setting the age weight to 0 works too, if any other weight separates them: with every weight 0 the two tie at priority 1 and the older submission, the trial, goes first.",
        )
        .hint("Which factor differs most between the two jobs in the fine-tune's favour? Age favours the trial by 0.167.")
        .number(
            "prio",
            "A site uses the weights of `priority_multifactor.html`'s worked example in prose (not its slurm.conf example): `PriorityWeightFairshare=5000`, `PriorityWeightJobSize=1000`, `PriorityWeightAge=1000`, the rest 0. The sweep trial has waited 30 hours (`PriorityMaxAge` is 7 days), its group's fair-share factor is 0.5, and it asks for 1 node and 16 cores of a cluster of 32 nodes and 2048 cores. What is its priority?",
            f64::from(sweep),
            "",
            &format!(
                "{sweep}. Age: 30/168 = 0.1786, × 1000 = 178.6. Fair share: 0.5 × 5000 = 2500. Size: (1/32 + 16/2048)/2 = 0.0195, × 1000 = 19.5. The sum is 2698.1, and the source keeps the whole part.
\nThe fine-tune, at fair share 1.0, waited 2 hours, 64 cores, gets {fine}: fair share is most of every priority under these weights, which is what the documentation's example meant by making it \"the dominant factor\". Note how little the size weight of 1000 adds to a one-node job: 19.5 here, 31.3 for the fine-tune."
            ),
        )
        .hint("Each factor times its weight, then add: age 30/168, fair share 0.5, size the mean of 1/32 and 16/2048.")
        .text(
            r#"
**Fair share.** Each account (and each user in it) has **shares**, set by an administrator (`sacctmgr modify account name=mobility set fairshare=50`, **not run**), and a **usage**: the CPU-seconds its jobs were charged, or a weighted sum of TRES (cores, memory, GPUs) where a partition sets `TRESBillingWeights`. Usage decays: "half of the original value cleared at age `PriorityDecayHalfLife`", 7 days by default, recomputed every `PriorityCalcPeriod`, 5 minutes. The source does it with a factor per second:

```c
decay_factor = 1 - (0.693 / decay_hl);   /* decay_hl in seconds */
real_decay = pow(decay_factor, (double)run_delta);
```

which is very nearly 0.5^(elapsed / half-life). So last month's heavy use is forgiven, and yesterday's is not. (`PriorityUsageResetPeriod`, `NONE` by default, can instead wipe usage on a calendar, for sites that sell fixed allocations.)

The **classic** factor, used only with `PriorityFlags=NO_FAIR_TREE`, is

```
F = 2**(-U/S)
```

(the page writes `2**(-U/S/d)`, with *d* the `FairShareDampeningFactor`, 1 by default), with *S* the normalized shares and *U* the normalized decayed usage (an "effective" usage that also counts the parent account's use). A group that used exactly its share has *U* = *S* and *F* = 0.5; one that used nothing has 1.0; one that used twice its share, 0.25.
"#,
        )
        .about(
            "decay",
            "`mobility` was charged 10 000 core-hours 14 days ago and nothing since. With the default `PriorityDecayHalfLife=7-0`, how much of it still counts as usage?",
            left,
            10.0,
            "core-hours",
            &format!(
                "{}. Fourteen days is two half-lives: 10 000 × 0.5² = 2 500. The source's per-second factor, (1 − 0.693/604 800) to the power 1 209 600, gives {:.1}, the same to a tenth of a per cent.
\nAt a half-life of 14 days, 5 000 would remain; at 1 day, 0.6. And with `PriorityDecayHalfLife=0` nothing decays at all, which the documentation pairs with a `PriorityUsageResetPeriod`.",
                grouped(left.round() as u128),
                left_src
            ),
        )
        .hint("How many half-lives is 14 days?")
        .text(
            r#"
**Fair Tree** is what Slurm uses unless `PriorityFlags=NO_FAIR_TREE`. It does not turn usage into a factor by a formula; it ranks. At each level of the account tree it gives every association a **Level Fairshare**,

```
LF = S / U
```

with *S* its shares over the shares of itself and its siblings, and *U* its usage over theirs: above 1 under-served, below 1 over-served, infinite with no usage. It sorts the siblings by *LF*, walks the tree depth first, and ranks users as it meets them. A user's factor is their rank over the number of user associations in the whole tree, active or not: the first of *n* gets *n*/*n* = 1.0. The point, from `fair_tree.html`: if account A has a higher *LF* than its sibling B, every user of A ranks above every user of B.

For two groups with equal shares and one user each, and no other users in the tree, the group that used less gets 1.0 and the other 0.5, however close their usage. To read it all (**not run**):

```
sshare -l -A mobility,vision    # shares, usage, Level FS and FairShare
sprio -w                        # the configured weights
sprio -l -u $USER               # each of your pending jobs, factor by factor
```

`sshare -l` shows "Level FS" for every association; `sprio -l` shows the weighted part of each factor beside the job's priority.
"#,
        )
        .figure(
            fig("bf-share"),
            "Four weeks of the two groups' use, in the model's units, 100 a day between them: in week one `mobility` takes 80 and `vision` 20, then 50 each. Each day's use is added at the end of the day and decays with the half-life you set. Above, `mobility`'s part of the two groups' decayed usage, against its share of 50% and the line at 55% that this figure calls level. Below the bars, the numbers on the day you pick: decayed usage, the classic factor and Fair Tree's Level Fairshare and factor, with one user in each group and no other users in the tree.",
        )
        .goal(
            "level",
            "Find the longest half-life, in the slider's steps of half a day, for which `mobility`, which took 80% of the machine in week one, is level again (no more than 55% of the decayed usage) by the end of day 14.",
            fig("bf-share"),
            "longest=1",
            &format!(
                "3 days. Week one's use is the same pattern as week two's, seven days older, so on day 14 it weighs *r* = 0.5^(7/*h*) times as much. `mobility`'s part is then 0.5 + 0.3 × *r*/(1 + *r*), which is at most 0.55 when *r* ≤ 0.2, that is *h* ≤ 7/log₂ 5 = 3.01 days. At 3 days the part is 0.5497; at 3.5 days, 0.56.
\nWith Slurm's default of 7 days, `mobility` holds {:.0}% on day 14 (classic factors {f_mob:.3} against {f_vis:.3}) and is level only on day {level7}; at 14 days, on day {level14}. That is the trade: a short half-life forgets quickly, so a group can use the machine heavily, wait a few days and do it again; a long one remembers a burst for weeks.",
                u7 * 100.0
            ),
        )
        .hint("Move the half-life down from 7 and watch the part on day 14 cross 55%.")
        .choice(
            "fairtree",
            "Under Fair Tree, `mobility` and `vision` have equal shares and one user each, and these are the only two user associations on the cluster. On some day `mobility`'s Level FS is 0.98 and `vision`'s 1.02. What fair-share factors does `sprio` show for their jobs?",
            &[
                "`mobility` 0.49 and `vision` 0.51",
                "`mobility` 0.5 and `vision` 1.0",
                "Both 0.5: they are within rounding of their share",
                "`mobility` 0.98 and `vision` 1.0",
            ],
            1,
            "Fair Tree ranks: `vision` has the higher Level FS, so its user ranks first of 2 and gets 2/2 = 1.0, and `mobility`'s user 1/2 = 0.5. A gap of 0.04 in Level FS makes a gap of 0.5 in the factor, so a fair-share weight of even a few hundred decides the order between the groups.
\nThe first answer is what the classic formula would give, roughly: it maps usage smoothly to a factor near 0.5. That is why `fair_tree.html` says the fair-share weight \"can be usefully set to a much smaller value than usual, possibly as low as 1 or 2 times the number of user associations\": a rank needs only enough weight to separate neighbours.",
        )
        .text(
            r#"
**The main scheduler.** Priority only orders the queue; something must start jobs. Slurm's main scheduling loop runs at events, a job submitted or ended, looking at up to `default_queue_depth` jobs (100), and every `sched_interval` seconds (60) over all pending jobs, limited only by `partition_job_depth`. It takes jobs in priority order and starts each that fits. In `sched_config.html`'s words, "once any job or job array task in a partition is left pending, no other jobs in that partition will be scheduled": the first job that cannot start stops the loop for its partition.

That rule protects the big job at the head. Without it, a stream of small jobs would always find a free core, and a job asking for 7 of 8 nodes would never see 7 free at once: **starvation**. But the rule is also expensive. While the head job waits for its nodes, the free ones stay free even for a job that would finish long before they are needed. That is the hole backfill fills.
"#,
        )
        .text(
            r#"
**Backfill** (`SchedulerType=sched/backfill`, the default) runs every `bf_interval` seconds (30). It takes every running job and assumes it ends at its **time limit**, not when it will really end, which no one knows. Then it goes down the queue in priority order, up to `bf_max_job_test` jobs (500 in the source and on `slurm.conf.html`; `sched_config.html` says 100, and the source wins), and for each it finds the earliest time, within `bf_window` minutes (1440) and to the nearest `bf_resolution` seconds (60), at which the nodes it asks for are free for its whole time limit. If that time is now, the job starts. If not, the job may get a **reservation**: those nodes, at that time, are marked taken for every job after it. A lower job therefore starts now only if it fits around the reservations of the jobs above it: it "does not delay the expected start time of any higher priority jobs". For speed, it reserves whole nodes.

How many reservations? The literature has two answers. **EASY** backfill, from Lifka's scheduler for the IBM SP at Argonne (1995), reserves for the first job in the queue only; any other job may start if it does not delay that one. **Conservative** backfill reserves for every job, so no job can be delayed by one below it; Mu'alem and Feitelson (*IEEE Transactions on Parallel and Distributed Systems*, 2001) compared the two. In Slurm the choice is `bf_job_part_count_reserve`, documented as "reserve resources for the specified count of highest priority jobs in each partition", and in `backfill.c`:

```c
if ((job_no_reserve == 0) && bf_job_part_count_reserve) {
        if (_check_bf_usage(job_ptr->part_ptr->bf_data->resv_usage,
                            bf_job_part_count_reserve, orig_sched_start))
                job_no_reserve = TEST_NOW_ONLY;
}
```

The default is 0, and 0 skips the check: every job the pass tests and cannot start gets a reservation. Slurm's default is conservative, within the jobs one pass tests and its window. `bf_job_part_count_reserve=1` counts reservations per partition and stops after the first: EASY, partition by partition.
"#,
        )
        .figure(
            fig("bf-chart"),
            "One backfill pass at minute 0 over 8 nodes, played job by job with **Next job**. Plain boxes: the running jobs A, B and C, drawn to the end of their time limits. Tinted boxes: the queue in priority order, J1 first; a solid edge starts now, a dashed edge is a reservation, and the list below says which. Your job is J5, whose nodes and time limit the sliders set; **Reservations** picks them for the top job only (EASY) or for every job (Slurm's default). The model plans in whole minutes, takes the lowest free nodes, and lets a job end in the minute the next begins; the jobs and times are its own. Under EASY the model still shows when a job without a reservation could start; Slurm does not compute one.",
        )
        .goal(
            "easyonly",
            "Give J5 a time limit with which it backfills now under EASY but not under conservative backfill.",
            fig("bf-chart"),
            "easy=1&cons=0",
            "Any limit from 91 to 150 minutes, on 1 or 2 nodes. Only N7 and N8 are free now. Under both rules J1 holds them from minute 150, so J5 must end by then. Under conservative backfill J3 holds a reservation too, from minute 90 on N1 to N3 and N7 to N8, the hole A leaves before J1 starts, and J5 must end by 90.
\nUnder EASY J5 starts, and the readout shows the price: J1 still starts at 150, but at the next pass J3 cannot use that hole: the model's estimate for it moves from 90 to 270. (Slurm itself computes no start time for a job that may not reserve, so `squeue --start` would have none to show.) EASY protects the head job; the jobs between it and you are on their own.",
        )
        .hint("Under conservative backfill, which reservation sits on N7 and N8 first? Under EASY, which one?")
        .goal(
            "toolong",
            "Back under Slurm's default, find a time limit for J5 that is one minute too long to backfill.",
            fig("bf-chart"),
            "over=1",
            "91 minutes, on 1 or 2 nodes. At 90 J5 ends as J3's reservation begins and starts now; at 91 it would overlap J3, so it waits for the first time its nodes are free for 91 minutes: minute 270 on 2 nodes, after J1 (240 on 1 node, when C ends). One minute of limit costs four and a half hours of waiting. Under EASY the edge is 150/151, set by J1.
\nThis is why the limit you write matters even when the job will not use it: the scheduler plans with the limit, never with your hopes.",
        )
        .hint("Find the longest limit that still starts now, then add a minute.")
        .text(
            r#"
**Honest limits.** Backfill can use a hole only if your time limit says you fit in it, so a limit close to the job's real run time starts sooner. A sweep trial of about an hour asked with `--time=08:00:00`, to be safe, never fits a hole shorter than 8 hours; asked with `--time=01:15:00` it fits many. Too short is worse: at the limit the job is killed (`TIMEOUT`), unless the site sets `OverTimeLimit`. A job with no `--time` gets the partition's `DefaultTime` or, where none is set, a limit from the partition's `MaxTime` or from a QOS or association: long, and so rarely a fit for a hole. Two options help (**not run**):

```
sbatch --time=01:15:00 trial.sh                      # what the job needs, with a margin
sbatch --time=02:00:00 --time-min=01:00:00 trial.sh  # backfill may lower it, not below 1 hour
```

With `--time-min`, "the job may have its `--time` limit lowered to a value no lower than `--time-min` if doing so permits the job to begin execution earlier", and the lowered limit is fixed when it starts: for a job that checkpoints, a way to take whatever hole there is.

`squeue --start -u $USER` shows each pending job's expected start, the one the last backfill pass set (**not run**). It moves. Running jobs end before their limits and the next pass plans with what is free; a job of higher priority arrives and is planned before yours; fair share changes as usage decays. Read it as the scheduler's present plan, not a promise.
"#,
        )
        .figure(
            fig("bf-early"),
            "The same queue played over time, J5 now fixed at 2 nodes and 120 minutes. The sliders set when A, B and C really end; their limits are still 90, 150 and 240 minutes, and the scheduler plans with those. The queued jobs run to their limits. A pass runs at minute 0 and whenever a job ends. In Slurm the main scheduler runs at the event and the next backfill pass follows within `bf_interval` (30 s), which a chart in minutes cannot tell apart. Boxes show what ran; a dashed line, a limit not used; the dots under the axis, the passes; the accent line, J1's reservation from the first pass.",
        )
        .goal(
            "early",
            "Make A, B or C end early so that J1, the head job, starts before the minute the first pass reserved for it.",
            fig("bf-early"),
            "early=1",
            "End B at 60 minutes, for example. At the pass at 60, J1 is planned first again: N4 and N5 are free, A's three nodes are due at 90, so J1 gets a new reservation at 90 and starts then, an hour before the 150 it was first given. End A at 40 as well, and the pass at 40 starts J3 in the hole A left; J1 waits for J3 and starts at 100.
\nEnding C early does not help J1: J1's nodes never included C's. Ending only A early helps J3, whose hole opens sooner, but J1 still waits for B. The head job moves earlier only when the nodes it waits for come free earlier, and a pass replans everyone from the top each time.",
        )
        .hint("J1 needs 7 nodes. Which running job's end decides when it has them?")
        .number(
            "headstart",
            "It is 12:00 on a partition of 16 nodes. Running: 6 nodes until 13:20, 4 nodes until 14:00 and 5 nodes until 15:30, at the end of their time limits; 1 node is idle. The job at the head of the queue asks for 12 nodes for 4 hours. How many minutes from now does its reservation start?",
            f64::from(head),
            "min",
            &format!(
                "{head} minutes, at 15:30. Free nodes: 1 now, 7 at 13:20, 11 at 14:00, 16 at 15:30. Only at 15:30 are 12 free, and the reservation holds 12 nodes from 15:30 to 19:30.
\nUntil 15:30 the free nodes are open to any lower job whose limit ends by then: from 13:20, 7 nodes for up to 130 minutes; from 14:00, 11 nodes for up to 90. If the 6-node job ends at 13:00 instead, nothing changes for the head job: it still needs the 5 nodes freed at 15:30."
            ),
        )
        .hint("Count the free nodes at each end time until there are 12.")
        .text(
            r#"
**Starvation, and what the figures leave out.** Reservations are what stop the big job starving: once it has one, no lower job may touch its nodes in that time. Under EASY the jobs below the head have none, and a stream of small jobs can delay them again and again; under Slurm's default each tested job holds one. But Slurm recomputes every reservation at every pass, in priority order, so a job of higher priority that arrives later is planned first and pushes yours back. Classic conservative backfill, which fixes a reservation when a job arrives and only moves it earlier, never does that.

The figures are models, and leave out:

- `bf_window`: a job whose earliest start is past the window (1440 minutes by default) gets no reservation ("StartTime set to time after current backfill window. No reservation created"), and can starve. The documentation advises a window "at least as long as the highest allowed time limit".
- `bf_resolution`: Slurm plans to the nearest 60 seconds, not to the minute exactly; a job that ends in the very second the next is due may not fit.
- `bf_max_job_test`: jobs past the 500th are not tested at all, get no reservation and have no expected start.
- Real run times: the figures' queued jobs run to their limits. Real ones end early, every pass finds holes, and jobs start out of order all the time.
- Partitions, QOS, accounting limits (`bf_min_prio_reserve`, `bf_min_age_reserve` and a QOS flag can also keep a job from reserving), node sharing, preemption, job arrays and `bf_continue`.

A `slurm.conf` that writes the defaults out (**not run**):

```
SchedulerType=sched/backfill
SchedulerParameters=bf_interval=30,bf_window=1440,bf_resolution=60,bf_max_job_test=500
PriorityType=priority/multifactor
PriorityDecayHalfLife=7-0
PriorityMaxAge=7-0
```
"#,
        )
        .number(
            "tested",
            "A busy partition holds 1 200 pending jobs, all eligible to start, and the site keeps the default `bf_max_job_test`. How many of them does one backfill pass leave without an expected start time?",
            f64::from(skipped),
            "jobs",
            &format!(
                "{skipped}, at least: a pass that runs out of time (`bf_max_time`, 30 s by default) stops earlier. A pass tests jobs in priority order and stops after 500 (the source's `DEF_BF_MAX_JOB_TEST`, 500; `sched_config.html` still says 100, and the source and `slurm.conf.html` agree on 500). The documentation: \"Until an attempt is made to backfill schedule a job, its expected initiation time value will not be set.\"
\nThose {skipped} cannot backfill in this pass either, however small. A low-priority 10-minute job at place 900 waits until enough jobs ahead of it start or leave; raising `bf_max_job_test` costs the controller time on every pass, which is why the documentation suggests a small value for large clusters."
            ),
        )
        .hint("The pass stops after a fixed number of jobs. What is the default in 26.11's source?")
        .text(
            "**What you can do now**

- Write a job's priority as Slurm's weighted sum, compute each factor (age, fair share, size, partition) and see why every weight 0 means first in, first out.
- Decay usage with a half-life, compute a classic fair-share factor, and rank two groups by Fair Tree's Level Fairshare.
- Read `sprio`, `sshare -l` and `squeue --start` for what they say about your queue.
- Play a backfill pass: plan from time limits, start what fits now, reserve for the rest, and say whether a job backfills under EASY or under Slurm's default.
- Find the head job's reservation, and the time limit that is one minute too long.
- Ask for an honest `--time`, with `--time-min` where a job can stop early, and explain why the expected start moves.

Next: what a job is given, and how it is held to it.",
        )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

// The backfill planner.

/// What a job asks for: whole nodes, and minutes of time limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ask {
    nodes: usize,
    limit: u32,
}

/// Each node's busy minutes, as half-open intervals.
type Grid = Vec<Vec<(u32, u32)>>;

/// Whether `node` is free for all of [`from`, `to`).
fn free_through(grid: &Grid, node: usize, from: u32, to: u32) -> bool {
    grid[node].iter().all(|&(a, b)| b <= from || a >= to)
}

/// The earliest time at or after `now` at which `ask.nodes` nodes are
/// free for the whole limit, and the lowest such nodes. The times tried
/// are now and the end of every busy interval, as Slurm's node-space
/// table does.
fn earliest(grid: &Grid, ask: Ask, now: u32) -> Option<(u32, Vec<usize>)> {
    if ask.nodes == 0 || ask.nodes > grid.len() {
        return None;
    }
    let mut times: Vec<u32> = grid
        .iter()
        .flatten()
        .map(|&(_, b)| b)
        .filter(|&b| b > now)
        .collect();
    times.push(now);
    times.sort_unstable();
    times.dedup();
    times.into_iter().find_map(|t| {
        let nodes: Vec<usize> = (0..grid.len())
            .filter(|&n| free_through(grid, n, t, t + ask.limit))
            .take(ask.nodes)
            .collect();
        (nodes.len() == ask.nodes).then_some((t, nodes))
    })
}

/// What a pass decided for a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// It starts now.
    Starts,
    /// It holds a reservation from `start`.
    Reserved,
    /// It could start at `start`, but holds nothing.
    Estimate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Decision {
    fate: Fate,
    start: u32,
    nodes: Vec<usize>,
}

/// One backfill pass at `now` over `queue`, in priority order, as
/// `backfill.c` does it: `reserve` is `bf_job_part_count_reserve`, where 0
/// reserves for every job that cannot start now. Jobs that start and
/// reservations are written into `grid`.
fn pass(grid: &mut Grid, now: u32, queue: &[Ask], reserve: usize) -> Vec<Decision> {
    let mut made = 0;
    queue
        .iter()
        .map(|&ask| {
            let Some((start, nodes)) = earliest(grid, ask, now) else {
                return Decision {
                    fate: Fate::Estimate,
                    start: u32::MAX,
                    nodes: Vec::new(),
                };
            };
            let fate = if start == now {
                Fate::Starts
            } else if reserve == 0 || made < reserve {
                made += 1;
                Fate::Reserved
            } else {
                Fate::Estimate
            };
            if fate != Fate::Estimate {
                for &n in &nodes {
                    grid[n].push((start, start + ask.limit));
                }
            }
            Decision { fate, start, nodes }
        })
        .collect()
}

/// How many jobs get a reservation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// The top job only: `bf_job_part_count_reserve=1`.
    Easy,
    /// Every job: Slurm's default, `bf_job_part_count_reserve=0`.
    Conservative,
}

impl Mode {
    fn from(i: usize) -> Self {
        if i == 0 {
            Self::Easy
        } else {
            Self::Conservative
        }
    }

    fn index(self) -> usize {
        usize::from(self == Self::Conservative)
    }

    fn reserve(self) -> usize {
        match self {
            Self::Easy => 1,
            Self::Conservative => 0,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Easy => "EASY",
            Self::Conservative => "conservative",
        }
    }
}

/// The nodes of the chart.
const NODES: usize = 8;
/// The last minute drawn.
const HORIZON: u32 = 480;
/// The jobs running at minute 0: name, first node, nodes, end of limit.
const RUNNING: [(&str, usize, usize, u32); 3] =
    [("A", 0, 3, 90), ("B", 3, 2, 150), ("C", 5, 1, 240)];
/// The queue above yours, in priority order.
const QUEUE: [(&str, Ask); 4] = [
    (
        "J1",
        Ask {
            nodes: 7,
            limit: 120,
        },
    ),
    (
        "J2",
        Ask {
            nodes: 3,
            limit: 120,
        },
    ),
    (
        "J3",
        Ask {
            nodes: 5,
            limit: 60,
        },
    ),
    (
        "J4",
        Ask {
            nodes: 2,
            limit: 180,
        },
    ),
];
const NAMES: [&str; 5] = ["J1", "J2", "J3", "J4", "J5"];
const LIMIT_MIN: u32 = 10;
const LIMIT_MAX: u32 = 300;

/// The running jobs' busy time: from 0 to the end of each limit.
fn running_grid() -> Grid {
    let mut grid: Grid = vec![Vec::new(); NODES];
    for (_, first, count, end) in RUNNING {
        for row in grid.iter_mut().skip(first).take(count) {
            row.push((0, end));
        }
    }
    grid
}

/// The queue with your job last.
fn queue_with(yours: Ask) -> Vec<Ask> {
    QUEUE.iter().map(|q| q.1).chain([yours]).collect()
}

/// Nodes as people read them: "N1–N3, N7–N8".
fn node_names(nodes: &[usize]) -> String {
    runs(nodes)
        .iter()
        .map(|&(a, len)| {
            if len == 1 {
                format!("N{}", a + 1)
            } else {
                format!("N{}\u{2013}N{}", a + 1, a + len)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Runs of consecutive nodes: (first, length).
fn runs(nodes: &[usize]) -> Vec<(usize, usize)> {
    let mut sorted = nodes.to_vec();
    sorted.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for n in sorted {
        match out.last_mut() {
            Some((a, len)) if *a + *len == n => *len += 1,
            _ => out.push((n, 1)),
        }
    }
    out
}

// The drawing both charts share.

const X0: f64 = 34.0;
const SCALE: f64 = 0.75;
const ROW_Y: f64 = 26.0;
const ROW_H: f64 = 20.0;

fn tx(t: u32) -> f64 {
    X0 + SCALE * f64::from(t.min(HORIZON))
}

fn ny(node: usize) -> f64 {
    ROW_Y + ROW_H * node as f64
}

/// The node rows and the time axis.
fn frame(svg: &mut Svg) {
    for n in 0..NODES {
        let y = ny(n);
        svg.text((4.0, y + 14.0), "lf-small lf-muted", &format!("N{}", n + 1));
        svg.rect((X0, y + 1.0, tx(HORIZON) - X0, ROW_H - 2.0), 2.0, "lf-soft");
    }
    let base = ny(NODES) + 2.0;
    svg.line((X0, base), (tx(HORIZON), base), "lf-rule");
    for t in (0..=HORIZON).step_by(60) {
        let x = tx(t);
        svg.line((x, base - 2.0), (x, base + 3.0), "lf-rule");
        let class = if t == HORIZON {
            "lf-end lf-tiny lf-muted"
        } else {
            "lf-mid lf-tiny lf-muted"
        };
        let label = if t == HORIZON {
            format!("{t} min")
        } else {
            t.to_string()
        };
        svg.text(
            (if t == HORIZON { x + 4.0 } else { x }, base + 14.0),
            class,
            &label,
        );
    }
}

/// A job's box over `nodes` from `start` to `end`, cut at the horizon,
/// one box for each run of nodes, with `name` inside where it fits.
fn job_box(svg: &mut Svg, nodes: &[usize], start: u32, end: u32, class: &str, name: &str) {
    if start >= HORIZON {
        return;
    }
    let (x0, x1) = (tx(start), tx(end));
    for (first, len) in runs(nodes) {
        let y = ny(first) + 2.0;
        let h = ROW_H * len as f64 - 4.0;
        svg.rect((x0 + 0.5, y, (x1 - x0 - 1.0).max(1.0), h), 3.0, class);
        if x1 - x0 >= 22.0 {
            svg.text(
                ((x0 + x1) / 2.0, y + h / 2.0 + 4.0),
                "lf-mid lf-small",
                name,
            );
        }
    }
}

// One backfill pass, played job by job.

/// A backfill pass over eight nodes, with your job last in the queue.
#[derive(Clone, Debug)]
pub struct Chart {
    mode: Mode,
    nodes: usize,
    limit: u32,
    /// The jobs of the queue the pass has reached.
    shown: usize,
}

impl Chart {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            mode: Mode::from(stop(spec.number("mode", 1.0), 0, 1) as usize),
            nodes: stop(spec.number("nodes", 2.0), 1, NODES as u32) as usize,
            limit: stop(spec.number("limit", 180.0), LIMIT_MIN, LIMIT_MAX),
            shown: 0,
        }
    }

    fn yours(&self) -> Ask {
        Ask {
            nodes: self.nodes,
            limit: self.limit,
        }
    }

    fn decide_as(mode: Mode, yours: Ask) -> Vec<Decision> {
        pass(&mut running_grid(), 0, &queue_with(yours), mode.reserve())
    }

    fn decide(&self) -> Vec<Decision> {
        Self::decide_as(self.mode, self.yours())
    }

    fn starts_as(mode: Mode, yours: Ask) -> bool {
        Self::decide_as(mode, yours)
            .last()
            .is_some_and(|d| d.fate == Fate::Starts)
    }

    /// The longest limit with which your job starts now, under `mode`.
    fn longest_as(mode: Mode, nodes: usize) -> Option<u32> {
        (LIMIT_MIN..=LIMIT_MAX)
            .rev()
            .find(|&limit| Self::starts_as(mode, Ask { nodes, limit }))
    }

    /// The higher jobs whose estimate the next pass moves, because your
    /// job started now: (name, this pass, next pass).
    fn delayed(&self) -> Vec<(&'static str, u32, u32)> {
        let now = self.decide();
        let Some(yours) = now.last().filter(|d| d.fate == Fate::Starts) else {
            return Vec::new();
        };
        let mut grid = running_grid();
        for &n in &yours.nodes {
            grid[n].push((0, self.limit));
        }
        let asks: Vec<Ask> = QUEUE.iter().map(|q| q.1).collect();
        let next = pass(&mut grid, 0, &asks, self.mode.reserve());
        QUEUE
            .iter()
            .zip(now.iter().zip(next.iter()))
            .filter(|(_, (a, b))| b.start > a.start)
            .map(|(q, (a, b))| (q.0, a.start, b.start))
            .collect()
    }

    fn fate_text(d: &Decision) -> String {
        match d.fate {
            Fate::Starts => format!("starts now on {}", node_names(&d.nodes)),
            Fate::Reserved => format!("reserved from {} min on {}", d.start, node_names(&d.nodes)),
            Fate::Estimate if d.start == u32::MAX => "can never fit".to_owned(),
            Fate::Estimate => format!("no reservation; model's estimate {} min", d.start),
        }
    }
}

impl Figure for Chart {
    fn size(&self) -> (u32, u32) {
        (400, 322)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let decided = self.decide();
        svg.text(
            (4.0, 16.0),
            "lf-small",
            &format!(
                "Pass at minute 0, {}: {} of 5 jobs tested",
                self.mode.name(),
                self.shown
            ),
        );
        frame(&mut svg);
        for (name, first, count, end) in RUNNING {
            let nodes: Vec<usize> = (first..first + count).collect();
            job_box(&mut svg, &nodes, 0, end, "lf-box", name);
        }
        for (i, d) in decided.iter().enumerate().take(self.shown) {
            let limit = if i < 4 { QUEUE[i].1.limit } else { self.limit };
            let class = match (d.fate, i) {
                (Fate::Starts, 4) => "lf-c6 lf-chosen".to_owned(),
                (Fate::Reserved, 4) => "lf-c6 lf-chosen lf-dash".to_owned(),
                (Fate::Starts, _) => format!("lf-c{}", i + 1),
                (Fate::Reserved, _) => format!("lf-c{} lf-dash", i + 1),
                (Fate::Estimate, _) => continue,
            };
            job_box(
                &mut svg,
                &d.nodes,
                d.start,
                d.start.saturating_add(limit),
                &class,
                NAMES[i],
            );
        }
        let top = ny(NODES) + 34.0;
        for (i, d) in decided.iter().enumerate() {
            let y = top + 16.0 * i as f64;
            let ask = if i < 4 { QUEUE[i].1 } else { self.yours() };
            let who = if i == 4 {
                format!("J5 (yours) {}\u{00d7}{} min", ask.nodes, ask.limit)
            } else {
                format!("{} {}\u{00d7}{} min", NAMES[i], ask.nodes, ask.limit)
            };
            svg.text(
                (4.0, y),
                if i == 4 {
                    "lf-small lf-bold"
                } else {
                    "lf-small"
                },
                &who,
            );
            let (class, what) = if i < self.shown {
                let class = match d.fate {
                    Fate::Starts => "lf-small lf-good",
                    Fate::Reserved => "lf-small",
                    Fate::Estimate => "lf-small lf-warn",
                };
                (class, Self::fate_text(d))
            } else {
                ("lf-small lf-muted", "not tested yet".to_owned())
            };
            svg.text((140.0, y), class, &what);
        }
        if self.shown == 5
            && let Some((name, a, b)) = self.delayed().first()
        {
            svg.text(
                (4.0, top + 84.0),
                "lf-small lf-warn",
                &format!("Next pass: the model's estimate for {name} moves from {a} to {b} min."),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "mode",
                "Reservations",
                &["EASY: top job", "Every job"],
                self.mode.index(),
            ),
            slider(
                "nodes",
                "J5's nodes",
                (1.0, NODES as f64, 1.0),
                self.nodes as f64,
                format!("{}", self.nodes),
            ),
            slider(
                "limit",
                "J5's time limit",
                (f64::from(LIMIT_MIN), f64::from(LIMIT_MAX), 1.0),
                f64::from(self.limit),
                format!("{} min", self.limit),
            ),
            button(
                "next",
                if self.shown < 5 {
                    "Next job"
                } else {
                    "Play the pass again"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("mode") {
            self.mode = Mode::from(i);
            self.shown = 5;
        }
        if let Some(v) = action.set("nodes") {
            self.nodes = stop(v, 1, NODES as u32) as usize;
            self.shown = 5;
        }
        if let Some(v) = action.set("limit") {
            self.limit = stop(v, LIMIT_MIN, LIMIT_MAX);
            self.shown = 5;
        }
        if action.pressed() == Some("next") {
            self.shown = if self.shown < 5 { self.shown + 1 } else { 0 };
        }
    }

    fn readout(&self) -> String {
        let decided = self.decide();
        let head = &decided[0];
        let yours = &decided[4];
        let edge = match Self::longest_as(self.mode, self.nodes) {
            Some(l) => format!(
                "with {} it starts now only with a limit of at most {l} min",
                if self.nodes == 1 {
                    "1 node".to_owned()
                } else {
                    format!("{} nodes", self.nodes)
                }
            ),
            None => format!("{} nodes never fit now", self.nodes),
        };
        let mut out = format!(
            "Under {} backfill J1 is reserved from {} min; your job ({} nodes, {} min) {}, and {edge}.",
            self.mode.name(),
            head.start,
            self.nodes,
            self.limit,
            Self::fate_text(yours),
        );
        if let Some((name, a, b)) = self.delayed().first() {
            out.push_str(&format!(
                " J1 still starts at {}, but at the next pass the model's estimate for {name} moves from {a} to {b} min.",
                head.start
            ));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        let yours = self.yours();
        let starts = Self::starts_as(self.mode, yours);
        all_wanted(goal, |key, want| match key {
            "easy" => flag(want, Self::starts_as(Mode::Easy, yours)),
            "cons" => flag(want, Self::starts_as(Mode::Conservative, yours)),
            "starts" => flag(want, starts),
            "over" => flag(
                want,
                !starts
                    && Self::longest_as(self.mode, self.nodes).is_some_and(|l| self.limit == l + 1),
            ),
            "mode" => want == self.mode.name(),
            "limit" => is(want, f64::from(self.limit)),
            _ => false,
        })
    }
}

// The same queue over time, with running jobs that end early.

/// J5 of the second chart.
const EARLY_J5: Ask = Ask {
    nodes: 2,
    limit: 120,
};

/// What happened when the queue was played over time.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Played {
    /// The first pass's decisions, for J1 to J5.
    first: Vec<Decision>,
    /// When and where each of J1 to J5 started.
    starts: Vec<Option<(u32, Vec<usize>)>>,
    /// The minutes at which a pass ran.
    passes: Vec<u32>,
}

/// Play the queue: a pass at 0 and at every end, planning with limits.
fn play(ends: [u32; 3], mode: Mode) -> Played {
    // (nodes, start, end of limit, real end)
    let mut active: Vec<(Vec<usize>, u32, u32, u32)> = RUNNING
        .iter()
        .zip(ends)
        .map(|(&(_, first, count, limit), end)| {
            ((first..first + count).collect(), 0, limit, end.min(limit))
        })
        .collect();
    let asks = queue_with(EARLY_J5);
    let mut pending: Vec<usize> = (0..asks.len()).collect();
    let mut starts = vec![None; asks.len()];
    let mut first = None;
    let mut passes = Vec::new();
    let mut t = 0;
    for _ in 0..64 {
        active.retain(|a| a.3 > t);
        let mut grid: Grid = vec![Vec::new(); NODES];
        for (nodes, start, limit_end, _) in &active {
            for &n in nodes {
                grid[n].push((*start, *limit_end));
            }
        }
        let wanted: Vec<Ask> = pending.iter().map(|&i| asks[i]).collect();
        let decided = pass(&mut grid, t, &wanted, mode.reserve());
        passes.push(t);
        if first.is_none() {
            first = Some(decided.clone());
        }
        let mut still = Vec::new();
        for (d, &i) in decided.iter().zip(&pending) {
            if d.fate == Fate::Starts {
                starts[i] = Some((t, d.nodes.clone()));
                let end = t + asks[i].limit;
                active.push((d.nodes.clone(), t, end, end));
            } else {
                still.push(i);
            }
        }
        pending = still;
        if pending.is_empty() {
            break;
        }
        match active.iter().map(|a| a.3).filter(|&e| e > t).min() {
            Some(next) => t = next,
            None => break,
        }
    }
    Played {
        first: first.unwrap_or_default(),
        starts,
        passes,
    }
}

/// The queue played over time while A, B and C end when the owner says.
#[derive(Clone, Debug)]
pub struct Early {
    ends: [u32; 3],
    mode: Mode,
}

impl Early {
    pub fn new(spec: &FigureSpec) -> Self {
        let end = |name: &str, i: usize| {
            let limit = RUNNING[i].3;
            stop(spec.number(name, f64::from(limit)), 10, limit)
        };
        Self {
            ends: [end("a", 0), end("b", 1), end("c", 2)],
            mode: Mode::from(stop(spec.number("mode", 1.0), 0, 1) as usize),
        }
    }

    fn played(&self) -> Played {
        play(self.ends, self.mode)
    }

    fn j1(p: &Played) -> (u32, u32) {
        let planned = p.first.first().map_or(0, |d| d.start);
        let started = p.starts[0].as_ref().map_or(u32::MAX, |s| s.0);
        (planned, started)
    }
}

impl Figure for Early {
    fn size(&self) -> (u32, u32) {
        (400, 310)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p = self.played();
        svg.text(
            (4.0, 16.0),
            "lf-small",
            &format!(
                "{} backfill, a pass at 0 and at every end",
                if self.mode == Mode::Easy {
                    "EASY"
                } else {
                    "Conservative"
                }
            ),
        );
        frame(&mut svg);
        for (i, (name, first, count, limit)) in RUNNING.into_iter().enumerate() {
            let nodes: Vec<usize> = (first..first + count).collect();
            let end = self.ends[i];
            job_box(&mut svg, &nodes, 0, end, "lf-box", name);
            if end < limit {
                for n in first..first + count {
                    let y = ny(n) + ROW_H / 2.0;
                    svg.line(
                        (tx(end) + 2.0, y),
                        (tx(limit), y),
                        "lf-line lf-dash lf-thin",
                    );
                }
            }
        }
        let asks = queue_with(EARLY_J5);
        for (i, s) in p.starts.iter().enumerate() {
            if let Some((t, nodes)) = s {
                let class = if i == 4 {
                    "lf-c6".to_owned()
                } else {
                    format!("lf-c{}", i + 1)
                };
                job_box(&mut svg, nodes, *t, t + asks[i].limit, &class, NAMES[i]);
            }
        }
        let (planned, _) = Self::j1(&p);
        let x = tx(planned);
        svg.line((x, ROW_Y - 2.0), (x, ny(NODES)), "lf-accent-line lf-dash");
        let base = ny(NODES) + 2.0;
        for &t in &p.passes {
            if t <= HORIZON {
                svg.circle((tx(t), base + 20.0), 3.0, "lf-dot");
            }
        }
        let top = base + 40.0;
        for (i, s) in p.starts.iter().enumerate() {
            let y = top + 16.0 * i as f64;
            let first = &p.first[i];
            let plan = match first.fate {
                Fate::Starts => "started in the first pass".to_owned(),
                Fate::Reserved => format!("first pass reserved {}", first.start),
                Fate::Estimate => format!("model's first estimate {}", first.start),
            };
            let start = s.as_ref().map_or("never started".to_owned(), |(t, _)| {
                format!("started at {t}")
            });
            let ask = asks[i];
            svg.text(
                (4.0, y),
                "lf-small",
                &format!("{} {}\u{00d7}{} min", NAMES[i], ask.nodes, ask.limit),
            );
            let class = match s {
                Some((t, _)) if *t < first.start => "lf-small lf-good",
                Some((t, _)) if *t > first.start => "lf-small lf-warn",
                _ => "lf-small",
            };
            svg.text((104.0, y), class, &format!("{start}; {plan}"));
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let end = |id: &'static str, label: &str, i: usize| {
            slider(
                id,
                label,
                (10.0, f64::from(RUNNING[i].3), 5.0),
                f64::from(self.ends[i]),
                format!("{} min", self.ends[i]),
            )
        };
        vec![
            end("a", "A really ends at", 0),
            end("b", "B really ends at", 1),
            end("c", "C really ends at", 2),
            pick(
                "mode",
                "Reservations",
                &["EASY: top job", "Every job"],
                self.mode.index(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        for (i, id) in ["a", "b", "c"].into_iter().enumerate() {
            if let Some(v) = action.set(id) {
                self.ends[i] = stop(v, 10, RUNNING[i].3);
            }
        }
        if let Some(i) = action.picked("mode") {
            self.mode = Mode::from(i);
        }
    }

    fn readout(&self) -> String {
        let p = self.played();
        let (planned, started) = Self::j1(&p);
        let list: Vec<String> = p
            .starts
            .iter()
            .enumerate()
            .map(|(i, s)| match s {
                Some((t, _)) => format!("{} {t}", NAMES[i]),
                None => format!("{} never", NAMES[i]),
            })
            .collect();
        format!(
            "A ends at {}, B at {} and C at {} min, under {} backfill: the first pass reserved minute {planned} for J1, which starts at {started}; the jobs start at {} min.",
            self.ends[0],
            self.ends[1],
            self.ends[2],
            self.mode.name(),
            list.join(", ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let p = self.played();
        let (planned, started) = Self::j1(&p);
        all_wanted(goal, |key, want| match key {
            "early" => flag(want, started < planned),
            "j1" => is(want, f64::from(started)),
            "mode" => want == self.mode.name(),
            _ => false,
        })
    }
}

// The multifactor sum.

/// A job of the queue: name, group (0 vision, 1 mobility), partition (0
/// cpu, 1 gpu, 2 interactive), minutes waited, cores on one node.
const PJOBS: [(&str, usize, usize, u32, u32); 5] = [
    ("fine-tune", 0, 1, 120, 64),
    ("sweep trial", 1, 1, 1800, 16),
    ("features", 1, 0, 360, 4),
    ("notebook", 0, 2, 15, 2),
    ("evaluation", 0, 0, 3000, 8),
];
const GROUPS: [&str; 2] = ["vision", "mobility"];
const PARTS: [&str; 3] = ["cpu", "gpu", "interactive"];
/// Each partition's `PriorityJobFactor`.
const PART_FACTOR: [f64; 3] = [1.0, 2.0, 4.0];
/// Fair Tree's factors, one user in each group.
const FS: [f64; 2] = [1.0, 0.5];
/// `PriorityMaxAge` in minutes: 7 days.
const MAX_AGE: f64 = 10_080.0;
const CLUSTER_NODES: f64 = 32.0;
const CLUSTER_CPUS: f64 = 2048.0;
const WEIGHT_IDS: [&str; 4] = ["age", "fs", "size", "part"];
const WEIGHT_NAMES: [&str; 4] = ["age", "fair share", "size", "partition"];

/// Five jobs' priorities from four weights.
#[derive(Clone, Debug)]
pub struct Factors {
    weights: [u32; 4],
}

impl Factors {
    pub fn new(spec: &FigureSpec) -> Self {
        let w = |id: &str, default: f64| stop(spec.number(id, default), 0, 10_000);
        Self {
            weights: [
                w("age", 1000.0),
                w("fs", 0.0),
                w("size", 0.0),
                w("part", 1000.0),
            ],
        }
    }

    /// The four factors of job `j`: age, fair share, size, partition.
    fn factors(j: usize) -> [f64; 4] {
        let (_, group, part, waited, cores) = PJOBS[j];
        let age = (f64::from(waited) / MAX_AGE).min(1.0);
        // priority_multifactor.c, favouring large jobs: the mean of the
        // node fraction and the CPU fraction.
        let size = (1.0 / CLUSTER_NODES + f64::from(cores) / CLUSTER_CPUS) / 2.0;
        let max_part = PART_FACTOR.iter().copied().fold(0.0, f64::max);
        [age, FS[group], size, PART_FACTOR[part] / max_part]
    }

    /// The weighted parts of job `j`'s priority.
    fn parts_with(weights: &[u32; 4], j: usize) -> [f64; 4] {
        let f = Self::factors(j);
        [0, 1, 2, 3].map(|k| f64::from(weights[k]) * f[k])
    }

    /// Job `j`'s priority: the sum, cut to a whole number, at least 1.
    fn priority_with(weights: &[u32; 4], j: usize) -> u32 {
        let sum: f64 = Self::parts_with(weights, j).iter().sum();
        (sum.floor() as u32).max(1)
    }

    /// The queue: by priority, then the older submission first.
    fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..PJOBS.len()).collect();
        order.sort_by(|&a, &b| {
            Self::priority_with(&self.weights, b)
                .cmp(&Self::priority_with(&self.weights, a))
                .then(PJOBS[b].3.cmp(&PJOBS[a].3))
        });
        order
    }

    fn place(&self, j: usize) -> usize {
        self.order().iter().position(|&k| k == j).unwrap_or(0)
    }

    fn fifo(&self) -> bool {
        self.weights.iter().all(|&w| w == 0)
    }
}

fn waited(minutes: u32) -> String {
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h", minutes / 60)
    }
}

impl Figure for Factors {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let order = self.order();
        let top = order
            .iter()
            .map(|&j| Self::priority_with(&self.weights, j))
            .max()
            .unwrap_or(1)
            .max(1);
        svg.text((4.0, 16.0), "lf-small lf-muted", "The queue, first to last");
        svg.text((396.0, 16.0), "lf-end lf-small lf-muted", "priority");
        for (k, name) in WEIGHT_NAMES.iter().enumerate() {
            let x = 4.0 + 98.0 * k as f64;
            svg.rect((x, 26.0, 12.0, 12.0), 2.0, &format!("lf-c{}", k + 1));
            svg.text((x + 17.0, 36.0), "lf-small", name);
        }
        let width = 384.0;
        for (place, &j) in order.iter().enumerate() {
            let y = 50.0 + 56.0 * place as f64;
            let (name, group, part, wait, cores) = PJOBS[j];
            let prio = Self::priority_with(&self.weights, j);
            svg.text(
                (4.0, y + 12.0),
                "lf-bold",
                &format!("{}. {name}", place + 1),
            );
            svg.text(
                (120.0, y + 12.0),
                "lf-small lf-muted",
                &format!(
                    "{}, {}, {}, {cores} cores",
                    GROUPS[group],
                    PARTS[part],
                    waited(wait)
                ),
            );
            svg.text(
                (396.0, y + 12.0),
                "lf-end lf-bold",
                &grouped(u128::from(prio)),
            );
            let f = Self::factors(j);
            svg.text(
                (4.0, y + 27.0),
                "lf-small lf-muted",
                &format!(
                    "age {:.3} \u{00b7} share {:.1} \u{00b7} size {:.4} \u{00b7} partition {:.2}",
                    f[0], f[1], f[2], f[3]
                ),
            );
            let mut x = 8.0;
            svg.rect((8.0, y + 34.0, width, 12.0), 2.0, "lf-soft");
            for (k, part) in Self::parts_with(&self.weights, j).iter().enumerate() {
                let w = width * part / f64::from(top);
                if w >= 0.5 {
                    svg.rect((x, y + 34.0, w, 12.0), 1.0, &format!("lf-c{}", k + 1));
                    x += w;
                }
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        WEIGHT_IDS
            .iter()
            .zip(WEIGHT_NAMES)
            .enumerate()
            .map(|(k, (id, name))| {
                slider(
                    id,
                    &format!("Weight of {name}"),
                    (0.0, 10_000.0, 500.0),
                    f64::from(self.weights[k]),
                    grouped(u128::from(self.weights[k])),
                )
            })
            .collect()
    }

    fn act(&mut self, action: &Action) {
        for (k, id) in WEIGHT_IDS.iter().enumerate() {
            if let Some(v) = action.set(id) {
                self.weights[k] = stop(v, 0, 10_000);
            }
        }
    }

    fn readout(&self) -> String {
        let list: Vec<String> = self
            .order()
            .iter()
            .map(|&j| {
                format!(
                    "{} {}",
                    PJOBS[j].0,
                    grouped(u128::from(Self::priority_with(&self.weights, j)))
                )
            })
            .collect();
        let tail = if self.fifo() {
            " Every weight is 0, so every job has priority 1 and the queue is in submit order."
        } else {
            ""
        };
        format!(
            "In queue order: {}; the fine-tune is {} the sweep trial.{tail}",
            list.join(", "),
            if self.place(0) < self.place(1) {
                "ahead of"
            } else {
                "behind"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "passes" => flag(want, self.place(0) < self.place(1)),
            "fifo" => flag(want, self.fifo()),
            "first" => PJOBS[self.order()[0]].0 == want,
            _ => false,
        })
    }
}

// Two groups' fair share over four weeks.

const DAYS: u32 = 28;
/// Each group's use on day `d` (1 to 28): `mobility`, `vision`.
fn day_use(d: u32) -> (f64, f64) {
    if d <= 7 { (80.0, 20.0) } else { (50.0, 50.0) }
}
/// The part of the decayed usage this figure calls level.
const LEVEL: f64 = 0.55;
const SHARE: f64 = 0.5;

/// Usage and fair share of two groups, with the half-life to set.
#[derive(Clone, Debug)]
pub struct Share {
    /// Half-life in half days.
    halves: u32,
    day: u32,
}

impl Share {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            halves: stop(spec.number("half", 7.0) * 2.0, 1, 28),
            day: stop(spec.number("day", 14.0), 1, DAYS),
        }
    }

    fn half(&self) -> f64 {
        f64::from(self.halves) / 2.0
    }

    /// Decayed usage of `mobility` and `vision` at the end of `day`.
    fn decayed_use(half: f64, day: u32) -> (f64, f64) {
        (1..=day).fold((0.0, 0.0), |(m, v), d| {
            let w = 0.5_f64.powf(f64::from(day - d) / half);
            let (um, uv) = day_use(d);
            (m + um * w, v + uv * w)
        })
    }

    /// `mobility`'s part of the decayed usage, and the total.
    fn u_mob(half: f64, day: u32) -> (f64, f64) {
        let (m, v) = Self::decayed_use(half, day);
        (m / (m + v), m + v)
    }

    fn level_at(half: f64, day: u32) -> bool {
        Self::u_mob(half, day).0 <= LEVEL + 1e-12
    }

    /// The first day after week one on which `mobility` is level.
    fn level_day(half: f64) -> Option<u32> {
        (8..=DAYS).find(|&d| Self::level_at(half, d))
    }

    fn longest(&self) -> bool {
        Self::level_at(self.half(), 14) && !Self::level_at(self.half() + 0.5, 14)
    }

    fn dx(day: f64) -> f64 {
        44.0 + 12.4 * day
    }

    fn uy(u: f64) -> f64 {
        // 0.3 at the bottom, 0.9 at the top.
        34.0 + (0.9 - u.clamp(0.3, 0.9)) / 0.6 * 120.0
    }
}

fn days_text(half: f64) -> String {
    if (half - 1.0).abs() < 1e-9 {
        "1 day".to_owned()
    } else if half.fract() == 0.0 {
        format!("{half:.0} days")
    } else {
        format!("{half:.1} days")
    }
}

impl Figure for Share {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let half = self.half();
        svg.text(
            (4.0, 16.0),
            "lf-small",
            &format!(
                "Half-life {}: mobility's part of the decayed usage",
                days_text(half)
            ),
        );
        for (u, label) in [(0.9, "90%"), (0.7, "70%"), (0.5, "50%"), (0.3, "30%")] {
            svg.text((38.0, Self::uy(u) + 4.0), "lf-end lf-tiny lf-muted", label);
        }
        svg.rect(
            (
                Self::dx(0.0),
                Self::uy(0.9),
                Self::dx(28.0) - Self::dx(0.0),
                120.0,
            ),
            2.0,
            "lf-soft",
        );
        svg.line(
            (Self::dx(0.0), Self::uy(SHARE)),
            (Self::dx(28.0), Self::uy(SHARE)),
            "lf-line lf-thin",
        );
        svg.line(
            (Self::dx(0.0), Self::uy(LEVEL)),
            (Self::dx(28.0), Self::uy(LEVEL)),
            "lf-accent-line lf-dash",
        );
        // Week one's part is 80% on every half-life, so the left end of the
        // plot stays clear for the names of the two lines.
        svg.text(
            (Self::dx(0.0) + 4.0, Self::uy(LEVEL) - 4.0),
            "lf-tiny lf-accent",
            "level 55%",
        );
        svg.text(
            (Self::dx(0.0) + 4.0, Self::uy(SHARE) + 12.0),
            "lf-tiny lf-muted",
            "share 50%",
        );
        let mut d = String::new();
        for day in 1..=DAYS {
            let (u, _) = Self::u_mob(half, day);
            let cmd = if day == 1 { 'M' } else { 'L' };
            d.push_str(&format!(
                "{cmd}{:.1} {:.1} ",
                Self::dx(f64::from(day)),
                Self::uy(u)
            ));
        }
        svg.path(d.trim_end(), "lf-none lf-live");
        let x = Self::dx(f64::from(self.day));
        svg.line((x, Self::uy(0.9)), (x, 216.0), "lf-rule");
        let (u, _) = Self::u_mob(half, self.day);
        svg.circle((x, Self::uy(u)), 4.0, "lf-dot");
        // The daily use: mobility below, vision above.
        for day in 1..=DAYS {
            let (m, v) = day_use(day);
            let x0 = Self::dx(f64::from(day - 1)) + 1.0;
            let w = 10.4;
            svg.rect((x0, 216.0 - m * 0.4, w, m * 0.4), 1.0, "lf-c1");
            svg.rect((x0, 216.0 - (m + v) * 0.4, w, v * 0.4), 1.0, "lf-c2");
        }
        for week in 0..4 {
            svg.text(
                (Self::dx(7.0 * f64::from(week) + 3.5), 230.0),
                "lf-mid lf-tiny lf-muted",
                &format!("week {}", week + 1),
            );
        }
        svg.rect((4.0, 168.0, 10.0, 10.0), 2.0, "lf-c1");
        svg.text((4.0, 192.0), "lf-tiny lf-muted", "mob.");
        svg.rect((4.0, 198.0, 10.0, 10.0), 2.0, "lf-c2");
        svg.text((4.0, 222.0), "lf-tiny lf-muted", "vis.");
        let (m, v) = Self::decayed_use(half, self.day);
        let (fm, fv) = (classic(u, SHARE), classic(1.0 - u, SHARE));
        let (lm, lv) = (SHARE / u, SHARE / (1.0 - u));
        let (rank_m, rank_v) = if lm > lv {
            ("1.0", "0.5")
        } else if lm < lv {
            ("0.5", "1.0")
        } else {
            ("1.0", "1.0")
        };
        let lines = [
            format!(
                "Day {}: decayed use mobility {m:.0}, vision {v:.0} ({:.1}%)",
                self.day,
                u * 100.0
            ),
            format!("Classic 2^(\u{2212}U/S): mobility {fm:.3}, vision {fv:.3}"),
            format!("Fair Tree LF = S/U: mobility {lm:.2}, vision {lv:.2}"),
            format!("Fair Tree factors: mobility {rank_m}, vision {rank_v}"),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((4.0, 252.0 + 17.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "half",
                "PriorityDecayHalfLife",
                (0.5, 14.0, 0.5),
                self.half(),
                days_text(self.half()),
            ),
            slider(
                "day",
                "Day",
                (1.0, f64::from(DAYS), 1.0),
                f64::from(self.day),
                format!("day {}", self.day),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("half") {
            self.halves = stop(v * 2.0, 1, 28);
        }
        if let Some(v) = action.set("day") {
            self.day = stop(v, 1, DAYS);
        }
    }

    fn readout(&self) -> String {
        let half = self.half();
        let (u, _) = Self::u_mob(half, self.day);
        let level = match Self::level_day(half) {
            Some(d) => format!("mobility is level again (at most 55%) on day {d}"),
            None => "mobility is not level again within four weeks".to_owned(),
        };
        format!(
            "With a half-life of {}, on day {} mobility holds {:.1}% of the decayed usage against a share of 50%: classic factors {:.3} for mobility and {:.3} for vision, and Fair Tree ranks {} first; {level}.",
            days_text(half),
            self.day,
            u * 100.0,
            classic(u, SHARE),
            classic(1.0 - u, SHARE),
            if u > 0.5 { "vision" } else { "mobility" },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "longest" => flag(want, self.longest()),
            "level" => flag(want, Self::level_at(self.half(), 14)),
            "half" => is(want, self.half()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn ask(nodes: usize, limit: u32) -> Ask {
        Ask { nodes, limit }
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(Factors::priority_with(&[1000, 5000, 1000, 0], 1), 2698);
        assert_eq!(Factors::priority_with(&[1000, 5000, 1000, 0], 0), 5043);
        assert!((decayed(10_000.0, 14.0, 7.0) - 2500.0).abs() < 1e-9);
        let src = decayed_by_source(10_000.0, 14.0, 7.0);
        assert!((src - 2500.7).abs() < 0.1, "{src}");
        assert!((decayed(10_000.0, 14.0, 14.0) - 5000.0).abs() < 1e-9);
        assert!((decayed(10_000.0, 14.0, 1.0) - 0.61).abs() < 0.01);
        assert_eq!(untested(1200, 500), 700);
        assert_eq!(head_start(), 210);
        assert!((classic(0.5, 0.5) - 0.5).abs() < 1e-12);
        assert!((classic(1.0, 0.5) - 0.25).abs() < 1e-12);
        assert!((classic(0.0, 0.5) - 1.0).abs() < 1e-12);
        // The size factors of the text.
        assert!((Factors::factors(1)[2] - 0.019_531_25).abs() < 1e-12);
        assert!((Factors::factors(0)[2] - 0.031_25).abs() < 1e-12);
        assert!((Factors::factors(1)[0] - 30.0 / 168.0).abs() < 1e-12);
    }

    #[test]
    fn the_planner_finds_the_first_fit() {
        let mut grid: Grid = vec![Vec::new(); 3];
        grid[0].push((0, 30));
        grid[1].push((10, 50));
        // Two nodes for 20 minutes: nodes 2 and... node 1 is free 0..10
        // only, node 0 from 30: at 30, nodes 0 and 2.
        assert_eq!(earliest(&grid, ask(2, 20), 0), Some((30, vec![0, 2])));
        assert_eq!(earliest(&grid, ask(1, 10), 0), Some((0, vec![1])));
        assert_eq!(earliest(&grid, ask(3, 10), 0), Some((50, vec![0, 1, 2])));
        assert_eq!(earliest(&grid, ask(4, 10), 0), None);
        assert_eq!(runs(&[6, 0, 1, 2, 7]), vec![(0, 3), (6, 2)]);
        assert_eq!(node_names(&[0, 1, 2, 6, 7]), "N1\u{2013}N3, N7\u{2013}N8");
        assert_eq!(node_names(&[5]), "N6");
    }

    #[test]
    fn the_pass_follows_backfill_c() {
        let cons = Chart::decide_as(Mode::Conservative, ask(2, 180));
        let starts: Vec<u32> = cons.iter().map(|d| d.start).collect();
        assert_eq!(starts, vec![150, 270, 90, 270, 270]);
        assert!(cons.iter().all(|d| d.fate == Fate::Reserved));
        assert_eq!(cons[0].nodes, vec![0, 1, 2, 3, 4, 6, 7]);
        assert_eq!(cons[2].nodes, vec![0, 1, 2, 6, 7]);
        let easy = Chart::decide_as(Mode::Easy, ask(2, 180));
        assert_eq!(easy[0].fate, Fate::Reserved);
        assert!(easy[1..].iter().all(|d| d.fate == Fate::Estimate));
        assert_eq!(easy[2].start, 90);
        // The head's reservation never depends on the jobs below it.
        for mode in [Mode::Easy, Mode::Conservative] {
            for nodes in 1..=NODES {
                for limit in [10, 90, 91, 150, 151, 300] {
                    let d = Chart::decide_as(mode, ask(nodes, limit));
                    assert_eq!(d[0].start, 150);
                }
            }
        }
        // Where J5 fits now.
        assert_eq!(Chart::longest_as(Mode::Conservative, 2), Some(90));
        assert_eq!(Chart::longest_as(Mode::Conservative, 1), Some(90));
        assert_eq!(Chart::longest_as(Mode::Easy, 2), Some(150));
        assert_eq!(Chart::longest_as(Mode::Easy, 3), None);
        let too_long = Chart::decide_as(Mode::Conservative, ask(2, 91));
        assert_eq!(too_long[4].fate, Fate::Reserved);
        assert_eq!(too_long[4].start, 270);
        // On 1 node, 91 minutes wait only for C's end.
        let one = Chart::decide_as(Mode::Conservative, ask(1, 91));
        assert_eq!((one[4].fate, one[4].start), (Fate::Reserved, 240));
        let easy_long = Chart::decide_as(Mode::Easy, ask(2, 151));
        assert_eq!(
            (easy_long[4].fate, easy_long[4].start),
            (Fate::Estimate, 270)
        );
    }

    #[test]
    fn the_chart_goals_are_reachable() {
        let mut f = Chart::new(&fig("bf-chart"));
        assert!(!f.reached("easy=1&cons=0"));
        assert!(!f.reached("over=1"));
        f.act(&set("limit", 120.0));
        assert!(f.reached("easy=1&cons=0"));
        // EASY pays with J3's estimate.
        f.act(&Action::Pick("mode".into(), 0));
        assert_eq!(f.delayed(), vec![("J3", 90, 270)]);
        assert!(f.readout().contains("from 90 to 270"));
        assert!(f.draw().contains("Next pass"));
        f.act(&set("limit", 90.0));
        assert!(f.delayed().is_empty());
        // One minute too long, under the default.
        let mut f = Chart::new(&fig("bf-chart"));
        f.act(&set("limit", 91.0));
        assert!(f.reached("over=1&mode=conservative"));
        f.act(&set("limit", 90.0));
        assert!(!f.reached("over=1") && f.reached("starts=1"));
        f.act(&Action::Pick("mode".into(), 0));
        f.act(&set("limit", 151.0));
        assert!(f.reached("over=1&mode=EASY"));
        f.act(&set("nodes", 3.0));
        assert!(!f.reached("over=1"));
    }

    #[test]
    fn the_chart_plays_job_by_job() {
        let mut f = Chart::new(&fig("bf-chart"));
        assert_eq!(f.shown, 0);
        assert!(f.draw().contains("not tested yet"));
        let press = Action::Press("next".into());
        for k in 1..=5 {
            f.act(&press);
            assert_eq!(f.shown, k);
        }
        let d = f.draw();
        assert!(d.contains("reserved from 150 min on N1\u{2013}N5, N7\u{2013}N8"));
        assert!(d.contains("J5 (yours)"));
        assert!(d.contains("lf-dash"));
        assert!(
            f.controls().iter().any(
                |c| matches!(c, Control::Button { label, .. } if label == "Play the pass again")
            )
        );
        f.act(&press);
        assert_eq!(f.shown, 0);
        assert!(f.readout().contains(
            "J1 is reserved from 150 min; your job (2 nodes, 180 min) reserved from 270 min"
        ));
    }

    #[test]
    fn early_ends_are_played_over_time() {
        let p = play([90, 150, 240], Mode::Conservative);
        let starts: Vec<u32> = p.starts.iter().map(|s| s.as_ref().unwrap().0).collect();
        assert_eq!(starts, vec![150, 270, 90, 270, 270]);
        assert_eq!(p.passes, vec![0, 90, 150, 240, 270]);
        let p = play([40, 60, 240], Mode::Conservative);
        let starts: Vec<u32> = p.starts.iter().map(|s| s.as_ref().unwrap().0).collect();
        assert_eq!(starts, vec![100, 220, 40, 220, 220]);
        let p = play([90, 60, 240], Mode::Conservative);
        assert_eq!(p.starts[0].as_ref().unwrap().0, 90);
        // C's end does not help J1.
        let p = play([90, 150, 100], Mode::Conservative);
        assert_eq!(p.starts[0].as_ref().unwrap().0, 150);
        // Under EASY, J5 takes N7 and N8 at once.
        let p = play([90, 150, 240], Mode::Easy);
        assert_eq!(p.starts[4].as_ref().unwrap().0, 0);
        assert_eq!(p.starts[0].as_ref().unwrap().0, 150);
        assert_eq!(p.starts[2].as_ref().unwrap().0, 270);
        // An early end of A lets J2 start in the hole at 30.
        let p = play([30, 150, 240], Mode::Conservative);
        assert_eq!(p.starts[1].as_ref().unwrap().0, 30);
    }

    #[test]
    fn the_early_goal_is_reachable() {
        let mut f = Early::new(&fig("bf-early"));
        assert!(!f.reached("early=1"));
        assert!(f.reached("j1=150"));
        f.act(&set("b", 60.0));
        assert!(f.reached("early=1&j1=90"));
        f.act(&set("a", 40.0));
        assert!(f.reached("early=1&j1=100"));
        assert!(f.readout().contains("starts at 100"));
        assert!(f.draw().contains("lf-accent-line"));
        f.act(&set("a", 0.0));
        assert_eq!(f.ends[0], 10);
    }

    #[test]
    fn the_factors_order_the_queue() {
        let mut f = Factors::new(&fig("bf-factors"));
        let names = |f: &Factors| f.order().iter().map(|&j| PJOBS[j].0).collect::<Vec<_>>();
        assert_eq!(
            names(&f),
            vec![
                "notebook",
                "sweep trial",
                "evaluation",
                "fine-tune",
                "features"
            ]
        );
        assert!(!f.reached("passes=1"));
        f.act(&set("fs", 500.0));
        assert!(f.reached("passes=1"));
        assert_eq!(Factors::priority_with(&f.weights, 0), 1011);
        assert_eq!(Factors::priority_with(&f.weights, 1), 928);
        // Size alone cannot do it within the slider.
        let mut g = Factors::new(&fig("bf-factors"));
        g.act(&set("size", 10_000.0));
        assert!(!g.reached("passes=1"));
        // Halve the age weight and size can do it.
        g.act(&set("age", 500.0));
        g.act(&set("size", 7500.0));
        assert!(g.reached("passes=1"));
        assert_eq!(Factors::priority_with(&g.weights, 0), 740);
        assert_eq!(Factors::priority_with(&g.weights, 1), 735);
        g.act(&set("size", 7000.0));
        assert!(!g.reached("passes=1"));
        // Every weight 0: first in, first out.
        let mut h = Factors::new(&fig("bf-factors"));
        h.act(&set("age", 0.0));
        h.act(&set("part", 0.0));
        assert!(h.reached("fifo=1&first=evaluation"));
        assert!(!h.reached("passes=1"));
        assert!(h.readout().contains("submit order"));
        assert!(f.draw().contains(">1\u{202f}011<"));
    }

    #[test]
    fn the_share_follows_the_decay() {
        let (u, _) = Share::u_mob(7.0, 14);
        assert!((u - 0.6).abs() < 1e-9);
        assert!((classic(u, 0.5) - 0.4353).abs() < 1e-4);
        assert_eq!(Share::level_day(7.0), Some(20));
        assert_eq!(Share::level_day(14.0), Some(26));
        assert_eq!(Share::level_day(3.0), Some(14));
        assert!((Share::u_mob(3.0, 14).0 - 0.549_67).abs() < 1e-4);
        assert!((Share::u_mob(3.5, 14).0 - 0.56).abs() < 1e-9);
        let mut f = Share::new(&fig("bf-share"));
        assert!(!f.reached("longest=1"));
        f.act(&set("half", 3.0));
        assert!(f.reached("longest=1&level=1"));
        f.act(&set("half", 2.5));
        assert!(f.reached("level=1") && !f.reached("longest=1"));
        f.act(&set("half", 3.5));
        assert!(!f.reached("level=1"));
        let d = f.draw();
        assert!(d.contains("Fair Tree factors: mobility 0.5, vision 1.0"));
        assert!(f.readout().contains("ranks vision first"));
    }
}
