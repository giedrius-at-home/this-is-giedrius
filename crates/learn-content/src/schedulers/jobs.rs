//! Lesson 1: a job, a queue, a partition.
//!
//! Its figures: a batch script put together option by option, with the
//! allocation it asks for drawn on four nodes of a partition and refused
//! as Slurm refuses it; one job's life through Slurm's states, with the
//! state and exit code `sacct` keeps at the end; a request billed under
//! LUMI's four billing rules; and a job array of 365 tasks over a night
//! with a throttle.
//!
//! Slurm's commands, options, states, reasons and defaults are from the
//! documentation of Slurm 26.11 (slurm.schedmd.com, whose pages say
//! "Version 26.11") and, for the exit codes and the submission errors,
//! from the source at tag `slurm-26-11-0-1`. LUMI's partitions, nodes
//! and billing are from docs.lumi-supercomputer.eu as read on
//! 9 December 2026; Snellius's SBU from NWO's call for computing time 2025 (published by SURF).
//! Nothing of Slurm runs on the machine this was written on: every
//! command is marked as not run.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![jobs()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "job-script" => Box::new(Script::new(spec)),
        "job-states" => Box::new(States::new(spec)),
        "job-cost" => Box::new(Cost::new(spec)),
        "job-array" => Box::new(Array::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn jobs() -> Lesson {
    Lesson::new("schedulers", "jobs", "A job, a queue, a partition", 25)
        .summary("Write a Slurm batch script that asks for exactly what a job needs, read why it waits and how it ended, and compute what it costs and how long an array of tasks takes.")
        .text(
            r##"
So far other people's schedulers have worked for you without the name. Databricks picks your machines; Spark's driver hands tasks to executors (*Distributed dataflow*). This course is about the scheduler of a shared cluster: first as a user, then as the one who runs it.

Why does a cluster need one at all? Your laptop has a scheduler too (*Processes, signals and the scheduler*): it **time-slices**. Ten processes on eight cores all run, each for a few milliseconds at a time, and each runs slower. On a shared cluster that would be wrong in three ways:

- **Many users, fewer machines.** Hundreds of people want more than the cluster has. Someone has to decide who goes first.
- **Jobs that need many machines at once.** An MPI program of 512 ranks (*Parallel programming*) or a training run on 32 GPUs is useless with 511 ranks running and one waiting for a time slice: they all wait for the slowest.
- **Machines that must not be oversubscribed.** Two jobs that each fill a node's memory cannot share it; two training runs on one GPU both slow to a crawl.

So a batch scheduler **space-shares**: it gives a job whole cores, an amount of memory and whole GPUs, for a stated time, and gives them to no one else meanwhile. A job that does not fit now waits in a queue. This course follows **Slurm 26.11**, the release of 24 November 2026; every command and default is from its documentation unless said otherwise. Slurm runs, among many others, LUMI, the EuroHPC machine in Kajaani, Finland, and Snellius, the Dutch national supercomputer at SURF.
"##,
        )
        .text(
            r##"
Slurm's own overview names the pieces, and the rest of the course uses its words:

- A **node** is "the compute resource in Slurm": one machine, with its cores, memory and GPUs.
- A **partition** groups nodes "into logical sets", each with its own limits on size and time. "The partitions can be considered job queues": other schedulers call them queues.
- A **job** is an allocation "of resources assigned to a user for a specified amount of time". Not a program: a reservation of nodes, cores, memory and GPUs, with a clock.
- A **job step** is one of the "sets of (possibly parallel) tasks within a job", started inside the allocation with `srun`. A job may run many steps, one after another or side by side.
- A **task** is one process of a step. An MPI program of 64 ranks is one step of 64 tasks; a training run with one process per GPU is one step of as many tasks as GPUs.

On LUMI the partitions are of two kinds, in its documentation's words: some "are available for allocation by node", where "your jobs use all resources available on the node and won't share the node with other jobs" (`standard` for CPUs, `standard-g` for GPUs); others "are available for allocation by resources", where a job asks for "only part of the resources (cores, gpus, and memory)" and may share a node (`small`, `small-g`, `debug`, `dev-g`). A LUMI-C node has 128 cores and, on 1 888 of its 2 048 nodes, 256 GiB (the other 160 have 512 GiB or 1 TiB, and sit in `small`); a LUMI-G node has 64 cores (56 usable by jobs), 512 GiB (480 GB usable) and four MI250X modules, which LUMI counts as 8 GPUs, one for each of a module's two dies (GCDs): "one MI250x module is considered as two GPUs".
"##,
        )
        .choice(
            "space",
            "A partition's nodes have 128 cores each. Every one is busy: the last idle node was taken a second ago by another job of 128 cores. Now you submit a job of one task of 128 cores. On your laptop, two processes that each want every core both run. What does Slurm do with your job?",
            &[
                "Starts it on the taken node; the two jobs share its cores by time slices",
                "Starts it at once on the cores that are free across several nodes",
                "Keeps it PENDING until 128 cores are free on one node",
                "Refuses it at submission, since no node is free",
            ],
            2,
            "It waits. A partition's `OverSubscribe` setting decides whether a resource may be given to more than one job at a time, and its default in 26.11 is `NO`. Your job is accepted (a request that some node could hold is never refused for being busy), stays **PENDING**, and starts when a node with 128 free cores appears.
\nTime-slicing is what the laptop's kernel does and exactly what a batch scheduler is built to avoid: your job would finish later than it planned, and so would the other. Gathering free cores from several nodes is not an option either: a task is one process, and its 128 cores must be on one node, since a process cannot span two machines.",
        )
        .hint("A batch scheduler space-shares: whole cores, for a stated time, to one job.")
        .text(
            r##"
You ask for an allocation with a **batch script**: a shell script whose first lines, starting with `#SBATCH`, are options for `sbatch`. The 26.11 `sbatch` page: "#SBATCH directives are read directly by Slurm, so shell-specific syntax including variable names will be read as literal text. Once the first non-comment, non-whitespace line has been reached in the script, no more #SBATCH directives will be processed." Here is the weekly fine-tune of the course's running example, a Dutch university team's model trained on `trips`, for LUMI's `small-g` (written from the 26.11 pages, not checked against LUMI's own configuration, and not run: there is no Slurm on the machine this was written on):

```bash
#!/bin/bash
#SBATCH --job-name=finetune
#SBATCH --partition=small-g
#SBATCH --nodes=1
#SBATCH --ntasks=4
#SBATCH --cpus-per-task=7
#SBATCH --mem=240G
#SBATCH --gres=gpu:4
#SBATCH --time=12:00:00
#SBATCH --output=finetune-%j.out

srun python train.py --config finetune.yaml
```

`sbatch finetune.sh` sends the script to the controller and returns at once with a job id; the documentation's example prints `Submitted batch job 34987`. The script "may sit in the queue of pending jobs for some time". When the allocation is granted, "Slurm runs a single copy of the batch script on one of the allocated nodes", typically the first. The script itself is the **batch step**; each `srun` in it starts one more step, here 4 tasks, one process for each GPU, as in *Distributed training*. Output goes to `finetune-<id>.out`, written on that first node.
"##,
        )
        .text(
            r##"
The options that matter, from the 26.11 `sbatch` page:

- `--partition`: "Request a specific partition for the resource allocation." Without it, the partition marked `Default=YES`.
- `--nodes` (`-N`): "a minimum of minnodes nodes". `--ntasks` (`-n`): the most tasks the job's steps will start; "If the --nodes option is not used, this option is used to implicitly determine the node count."
- `--cpus-per-task` (`-c`): processors for each task. A task of a PyTorch `DataLoader` with 8 workers wants 8 or more.
- `--mem`: "the real memory required per node", in mebibytes unless you add `K`, `M`, `G` or `T`. `--mem-per-cpu`: "Minimum memory required per usable allocated CPU." So `--mem-per-cpu=2G` with 32 CPUs on a node is 64 GiB on that node. The two (and `--mem-per-gpu`) "are mutually exclusive". `--mem=0` "grants the job access to all of the memory on each node".
- `--gres=gpu:4`: generic resources "requested per node". `--gpus` (`-G`): "the total number of GPUs required for the job".
- `--time` (`-t`): "a limit on the total run time of the job allocation", as `minutes`, `hours:minutes:seconds` or `days-hours:minutes:seconds`; without it, the partition's default.
- `--array=1-365%16` and `--dependency=afterok:<jobid>`: the end of this lesson.

The figure is a batch script you put together by pressing **−** and **+** on its lines. Below it, four nodes of the partition named in the script, and the allocation the script asks for drawn on them, or Slurm's refusal.
"##,
        )
        .figure(
            fig("job-script"),
            "A batch script and what it asks of four nodes. The model's partitions have the shape of LUMI's nodes: `small`, nodes of 128 cores and 256 GiB with no GPUs; `small-g`, nodes of 56 cores, 480 GiB and 8 GPUs, what LUMI leaves to jobs of its 64 cores and 512 GiB; both with a `MaxTime` of 3 days, as on LUMI. (LUMI's real `small` also holds its 160 nodes of 512 GiB and 1 TiB; the model leaves them out, so on LUMI only a request over 1 TiB a node is refused.) Tasks are spread evenly over the nodes, so a node holds tasks ÷ nodes, rounded up. Press **−** or **+** on a line; pick how memory is asked for under the drawing.",
        )
        .goal(
            "finetune",
            "Make a script for the weekly fine-tune: on one node, with 4 GPUs, that Slurm accepts and could start.",
            fig("job-script"),
            "part=small-g&nodes=1&gpus=4&fits=1",
            "Partition `small-g`, `--nodes=1`, `--gres=gpu:4`, and cores, memory and time within what one node holds: 56 cores, 480 GiB and 3 days. The script above, 4 tasks of 7 cores with `--mem=240G` for 12 hours, takes 28 of the 56 cores LUMI leaves usable, 240 of 480 GB and 4 of 8 GPUs (LUMI's billing page: \"Although the billing slices are 8 cores and 64 GB, request at most 7 CPU cores and 60 GB of memory for each GCD.\"). The other half is free for another job, because `small-g` allocates by resources; ask for 8 cores and 64 GB a GCD and you would leave GCDs that no one can use.
\nOn `small` the same request is refused: its nodes have no GPUs at all. Note that `--gres` counts **per node**: with `--nodes=2` and `--gres=gpu:4` you would get 8 GPUs, 4 on each. `--gpus=4` would be 4 for the whole job, spread as Slurm likes.",
        )
        .hint("Pick the partition whose nodes have GPUs first, then keep every bar on the first node within its box.")
        .goal(
            "toomuch",
            "Now make Slurm refuse a script because it asks for more memory than any node of its partition has.",
            fig("job-script"),
            "memfail=1",
            "Ask for more than 256 GiB a node on `small` (or more than 480 GiB on `small-g`), with `--mem` or with `--mem-per-cpu` times the CPUs a node gets. The submission fails at once: `sbatch` reports `Batch job submission failed: Requested node configuration is not available`, the text of `ESLURM_REQUESTED_NODE_CONFIG_UNAVAILABLE` in the 26.11 source, and the job never runs (`sacct` may list it as FAILED).
\nCompare a time limit over the partition's `MaxTime`: that job *is* accepted and sits PENDING with the reason `PartitionTimeLimit`, \"possibly indefinitely\" in the `sbatch` page's words, because 26.11's default `EnforcePartLimits=NO` checks partition limits when scheduling, not at submission; many sites set `EnforcePartLimits=ALL`, which refuses such a job at submission. A wrong request does not always fail loudly: read `squeue`'s reason.",
        )
        .hint("Raise the memory line until it is past the node's memory, or switch to `--mem-per-cpu` and raise the cores.")
        .number(
            "permem",
            "A script asks for `--nodes=1 --ntasks=4 --cpus-per-task=8 --mem-per-cpu=2G`. How much memory, in GiB, does the job get on its node?",
            64.0,
            "GiB",
            "4 tasks × 8 CPUs = 32 CPUs on the node, and `--mem-per-cpu` gives each 2 GiB: 32 × 2 = 64 GiB. Set the same in the figure, with memory as `--mem-per-cpu`: the memory bar reads 64 of 256.
\nThe trap: `--mem-per-cpu` scales with everything that adds CPUs. Raise `--cpus-per-task` to 32 for a faster `DataLoader` and the request becomes 256 GiB without your touching the memory line, which on a 256 GiB node is all of it. `--mem` is per node and does not move. Which one to use depends on what the program's memory grows with.",
        )
        .hint("Count the CPUs on the node first: tasks times CPUs a task.")
        .text(
            r##"
The `--time` limit is a promise, and Slurm holds you to it. From the 26.11 `sbatch` page: "When the time limit is reached, each task in each job step is sent SIGTERM followed by SIGKILL." The gap between the two is `KillWait`, 30 seconds by default. The job ends in the state **TIMEOUT**, and whatever it had not saved is lost.

So a limit that is too short loses the work. A limit that is too long is not free either: the scheduler plans with your limit, not with how long the job really takes, so a job that claims 3 days is harder to fit into a gap than one that claims 12 hours, and waits longer (the next lesson shows how). Ask for the time you expect plus a margin, and checkpoint. If the job must save something before the end, ask for a warning: `--signal=B:USR1@300` sends `SIGUSR1` to the batch shell 300 seconds before the end ("the signal may be sent up to 60 seconds earlier than specified"), and a `trap` in the script can save a checkpoint.

The commands you will use daily (all not run here):

```bash
sbatch finetune.sh                  # submit; prints the job id
squeue --me                         # your jobs: state and, if pending, the reason
scontrol show job 4242              # everything Slurm knows about one job
scancel 4242                        # cancel it, pending or running
salloc --partition=debug --time=30  # an allocation; by default its shell runs where you typed it
srun --pty bash                     # inside it: a step that is a shell on the allocated node
sacct -j 4242 -o JobID,JobName,State,ExitCode,Elapsed,MaxRSS
```
"##,
        )
        .text(
            r##"
`squeue` shows a job's state with a short code (PD, R, CG, …); the 26.11 page defines them:

- **PENDING** (PD), "awaiting resource allocation", and **RUNNING** (R), "currently has an allocation".
- **COMPLETING** (CG): "Some processes on some nodes may still be active." The job is ending; its nodes are being cleaned.
- Then one of the final states: **COMPLETED**, "all processes on all nodes with an exit code of zero"; **FAILED**, "non-zero exit code or other failure condition"; **CANCELLED** by a user or an administrator; **TIMEOUT**; **OUT_OF_MEMORY**; **NODE_FAIL**, "failure of one or more allocated nodes".

A few minutes after the end (`MinJobAge`, 300 s by default) `squeue` forgets the job; `sacct` remembers it, with an `ExitCode` written `status:signal`. The status is the batch script's exit code; the signal is the one that killed it, if one did. The 26.11 source gives the job's own line for the cases the next figure uses: a script that exits 1 is `FAILED` with `1:0`; a timed-out job is `TIMEOUT` with `0:0`, since the time limit, not the script, ended it; out of memory is `OUT_OF_MEMORY` with `0:125`, a value Slurm chose for it (its source: "0x80 is the signal flag and 253 - 128 = 125"); a failed node is `NODE_FAIL` with `1:0`. And a batch job whose node fails is **requeued** by default (`JobRequeue=1`): `sacct -D` (`--duplicates`) shows the failed run, which plain `sacct` hides behind the newest one, and the job goes back to PENDING, after a short delay, to start again from the beginning, unless you submitted it with `--no-requeue`.
"##,
        )
        .figure(
            fig("job-states"),
            "One job's life, as a model of Slurm's states. Press an event below the states: submit, let the cluster free a node, and then, while it runs, end it in one of six ways. The model's times: the script needs 40 minutes and asks for one hour; the events happen at fixed times, stated in the log. The states, their two-letter codes, the requeue on a node failure and the `sacct` exit codes are Slurm 26.11's.",
        )
        .goal(
            "timeout",
            "Bring the job to the end that `sacct` shows as `TIMEOUT`.",
            fig("job-states"),
            "state=TIMEOUT",
            "Submit, free a node, let it pass its time limit, and let it complete: at 01:00:00 every task gets `SIGTERM`, 30 seconds later `SIGKILL`, the job is COMPLETING while its node is cleaned, and then TIMEOUT. `sacct` shows `TIMEOUT` with `ExitCode` `0:0`: the exit code is no help in finding a timeout, the state is.
\nThe other ends are as easy to tell apart from `sacct`: `FAILED` with `1:0` is your script's error (read its output file); `OUT_OF_MEMORY` with `0:125` means the memory request, not the code, needs changing; `NODE_FAIL` is the cluster's fault, and the job went back to the queue unless `--no-requeue` was set. Try all of them, and the failed node with **--no-requeue** switched on.",
        )
        .hint("You need to submit and to get a node before the job can run past its limit. One more press after the limit takes it out of COMPLETING.")
        .text(
            r##"
A job that is PENDING says why in `squeue`'s last column. The reasons you will meet first, from the 26.11 `squeue` page:

- **Priority**: "One or more higher priority jobs exist for this partition or advanced reservation." Wait, or read the next lesson.
- **Resources**: "The job is waiting for resources to become available."
- **Dependency**: "a dependency on another job that has not been satisfied". **DependencyNeverSatisfied**: one "that will never be satisfied", because the job it waits for failed. It will not start; cancel it.
- **ReqNodeNotAvail**: "Some node specifically required by the job is not currently available": in use, reserved (often for maintenance), down or drained.
- **PartitionTimeLimit**: "The job's time limit exceeds its partition's current time limit." It will never start as it is. Lower the limit (`scontrol update JobId=4242 TimeLimit=2-00:00:00`; the `scontrol` page: "Only a privileged user can increase a running or suspended job's TimeLimit") or cancel and resubmit.
- **AssocGrp…Limit**: your association (your account and user) has used up a group limit, such as a budget of CPU minutes; ask whoever owns the budget. **AssocMax…Limit**: this one job asks for more than your association allows a single job; shrink the request.

`sinfo` shows the nodes' side. Its states, from the 26.11 page: **IDLE**, "not allocated to any jobs"; **MIXED**, "some of its CPUs ALLOCATED while others are IDLE", a by-resources node with room left; **ALLOCATED**; **DRAINING** and **DRAINED**, taken out of use "per system administrator request" (draining still runs its jobs, takes no new ones); **DOWN**, "unavailable for use". In its output they are shortened (`idle`, `mix`, `alloc`, `drng`, `drain`, `down`), and a `*` after a partition's name "identifies the default partition".
"##,
        )
        .multi(
            "reasons",
            "Your job has been PENDING all afternoon. Which of these readings of `squeue`'s reason are right? Tick all.",
            &[
                "`Priority`: other jobs in the partition rank above yours",
                "`Resources`: what it asks for is not free yet",
                "`PartitionTimeLimit`: it will start once the partition is less busy",
                "`DependencyNeverSatisfied`: the job it depends on ended in a way that can never satisfy it, so it will not start",
                "`ReqNodeNotAvail`: a node it needs is reserved, down or drained",
                "`AssocGrp…Limit`: the cluster is overloaded, and resubmitting helps",
            ],
            &[0, 1, 3, 4],
            "Four are right. `PartitionTimeLimit` is the dangerous one: the job asks for more time than the partition allows, and it waits until the limit or the request changes, not until the cluster is quiet. With 26.11's default `EnforcePartLimits=NO`, `sbatch` accepted it without a word; many sites set `EnforcePartLimits=ALL`, which refuses such a job at submission.
\n`AssocGrp…Limit` is not about the cluster's load at all: your association has used up a group limit, such as its CPU minutes. A new submission meets the same limit. And `DependencyNeverSatisfied` typically follows an `afterok` dependency whose job failed: nothing will ever release it.",
        )
        .hint("For each reason ask: will waiting alone ever start this job?")
        .text(
            r##"
A partition is policy, written by the administrators in `slurm.conf`. The 26.11 page's example:

```
PartitionName=DEFAULT MaxTime=30 MaxNodes=10 State=UP
PartitionName=debug Nodes=dev[0-8,18-25] Default=YES
PartitionName=batch Nodes=dev[9-17]  MinNodes=4
PartitionName=long Nodes=dev[9-17] MaxTime=120 AllowGroups=admin
```

The settings behind its behaviour, each from that page:

- `MaxTime`: "Maximum run time limit for jobs", in minutes or `days-hours:minutes:seconds`. `DefaultTime`: the limit "for jobs that don't specify a value"; if unset, a job without `--time` gets the partition's `MaxTime`.
- `Default=YES`: "jobs submitted without a partition specification will utilize this partition".
- `PriorityTier`: jobs in a partition with a higher value "will be evaluated by the scheduler before pending jobs in a partition with a lower PriorityTier value". Two partitions may hold the same nodes, as `batch` and `long` do here, with different limits and different rank.
- `Exclusive=NODE` "allocates whole nodes" (the partition option `Exclusive`, added in 26.05, "replaces the deprecated options OverSubscribe=EXCLUSIVE, ExclusiveUser, and ExclusiveTopo"; `NODE` takes the place of `OverSubscribe=EXCLUSIVE`). In such a partition jobs "receive all CPUs and generic resources on allocated nodes, but only as much memory as requested". LUMI's `standard` and `standard-g` work this way.
"##,
        )
        .text(
            r##"
What a job costs follows from the same partitions. A site bills an allocation against a budget, in its own units:

- **Snellius**: NWO's call for computing time 2025 (published by SURF) defines the unit: "Het gebruik van één core van een thin node voor de duur van één uur kost 1 SBU", one core of a thin node for one hour is 1 SBU (System Billing Unit). Its rates for other node types are on SURF's pages, which need a login, so this lesson works with LUMI's, which are public. The same Dutch call also hands out the Netherlands' share of LUMI.
- **LUMI**, from its billing page: `standard` "is operated in exclusive mode" and "128 CPU-core-hours are billed for every allocated node and per hour", whatever the job uses. Its example: 16 nodes for 12 hours is 16 × 128 × 12 = 24 576 CPU-core-hours. On `small` and `debug`, "if you use 2GB or less of memory per core, you are charged per allocated cores", and above that "per 2GB slice of memory": core-hours = max(cores, ⌈memory ÷ 2 GB⌉) × hours.
- On LUMI-G, "A GPU-hour corresponds to the allocation of a full MI250x module (2 GCDs)". `standard-g` bills 4 GPU-hours a node an hour. `small-g` bills "at a 0.5 rate per GCD allocated", and "per slice of 8 cores or 64 GB of memory": GPU-hours = max(⌈cores ÷ 8⌉, ⌈memory ÷ 64 GB⌉, GCDs) × hours × 0.5.

So the weekly fine-tune, 4 GCDs, 28 cores and 240 GB for 10 hours on `small-g`, is max(⌈28 ÷ 8⌉, ⌈240 ÷ 64⌉, 4) = max(4, 4, 4), and 4 × 10 × 0.5 = 20 GPU-hours; on `standard-g` it would take a whole node, 4 × 10 = 40.
"##,
        )
        .figure(
            fig("job-cost"),
            "One request billed under LUMI's rules for four of its partitions, as its billing page states them (memory in G, Slurm's unit, standing for LUMI's GB). Above, the rule and its terms, with the largest marked; below, what the job uses against what is billed. Used is cores × hours on LUMI-C, and GCDs × 0.5 × hours on LUMI-G. Press **−** or **+** for the GCDs.",
        )
        .goal(
            "eightfold",
            "Find a request for which a node-exclusive partition bills exactly eight times what the job uses.",
            fig("job-cost"),
            "exclusive=1&ratio=8",
            "On `standard`, 16 cores for any time: one node is billed, 128 core-hours an hour, and 16 are used, 128 ÷ 16 = 8. On `standard-g` the same happens with 1 GCD: 4 GPU-hours an hour billed for 0.5 used.
\nThat is the price of a node-exclusive partition: it is the right place for a job that fills nodes, an MPI program of 128 ranks a node, a training run on all 8 GCDs, and an expensive place for anything smaller. A job of 16 cores belongs on `small`, where it pays for its 16 (as long as it keeps to 2 GB a core).",
        )
        .hint("Pick `standard` and lower the cores. When is 128 eight times the cores?")
        .about(
            "nightly",
            "The team's nightly feature build is 365 tasks, each 4 cores and 16 GB for 20 minutes, on LUMI's `small`. How many CPU-core-hours does one night bill?",
            973.3,
            0.5,
            "core-hours",
            "Each task: max(4 cores, 16 ÷ 2 = 8 slices) = 8, so memory, not cores, sets the bill. 8 × 20/60 h = 2.667 core-hours a task, and 365 × 2.667 = 973.3 core-hours a night. Set 4 cores, 16 G and 20 minutes on `small` in the figure: the slices are the marked term.
\nTwo lessons in it. Ask for 8 GB a task and the bill halves, to 486.7, if the program fits in 8 GB: measuring a task's memory (`sacct`'s `MaxRSS`, lesson three) pays. And had each task been a job on `standard`, every one would bill a whole node: 365 × 128 × 20/60 = 15 573.3 core-hours, 16 times as much for the same work.",
        )
        .hint("Per task: the larger of the cores and the 2 GB slices, times the hours. Then times 365.")
        .text(
            r##"
365 tasks of the same script with different days is what a **job array** is for. One submission, many tasks, each told which one it is:

```bash
#!/bin/bash
#SBATCH --job-name=features
#SBATCH --partition=small
#SBATCH --array=1-365%16
#SBATCH --ntasks=1
#SBATCH --cpus-per-task=4
#SBATCH --mem=16G
#SBATCH --time=00:30:00
#SBATCH --output=features-%A_%a.out

DAY=$(date -d "2025-12-31 + ${SLURM_ARRAY_TASK_ID} days" +%F)
srun python build_features.py --day "$DAY"
```

`SLURM_ARRAY_TASK_ID` is the task's index, 1 to 365; the `date` line (GNU date, run here) turns 1 into `2026-01-01` and 365 into `2026-12-31`. `%A` and `%a` in the output name are the array's job id and the index. `%16` is the **throttle**: "A maximum number of simultaneously running tasks from the job array may be specified using a "%" separator". `squeue` shows the waiting tasks as one line, `4300_[17-365]`, with the reason `JobArrayTaskLimit` while the throttle holds them, and `scancel 4300` cancels them all.

Why an array and not a loop of 365 `sbatch` calls? The job array page: "Slurm creates a single job record when a job array is submitted", and makes a record for a task only when it starts. One request to the controller instead of 365, one record in its memory instead of 365, and one line in everyone's `squeue`. Tasks still count against `MaxJobCount` (10 000 by default; "Each task of a job array counts as one job"), and an index must stay below `MaxArraySize`, 1001 by default. The throttle is a courtesy to the other users and to the shared file system your 365 tasks all read from at once. To fine-tune only after the features are built, chain it: `sbatch --dependency=afterok:4300 finetune.sh`, which "can begin execution after the specified jobs have successfully executed", every task of the array.

On Databricks you would have written the same build as one job whose cluster has a node type and a number of workers, created when the job starts and torn down when it ends, with Spark's driver handing out the 365 days as tasks. Nobody else waits for those machines, because the cloud has more, and you pay for them whether Spark keeps them busy or not. A shared cluster has fixed machines and many users: you ask, you wait your turn, and you keep to what you asked.
"##,
        )
        .figure(
            fig("job-array"),
            "The nightly array over one night, as a model: 365 tasks of 20 minutes each, submitted at 22:00, wanted by 06:00, with a number of free slots (tasks the team's share of the partition can run at once) and the throttle `%k`. A task starts as soon as a slot is free and the throttle allows; the chart shows the tasks running through the night. Press **Play** to run the night; the readout says when the last task ends.",
        )
        .goal(
            "throttle",
            "With 40 free slots, find the smallest throttle at which the array still finishes by 06:00.",
            fig("job-array"),
            "smallest=1&slots=40",
            "`%16`. With 16 running at a time the array runs in waves of 20 minutes: ⌈365 ÷ 16⌉ = 23 waves, 460 minutes, and the last task ends at 05:40. With `%15` it needs ⌈365 ÷ 15⌉ = 25 waves, 500 minutes, and ends at 06:20.
\nThe night has 480 minutes, room for 24 waves, so the array needs at least ⌈365 ÷ 24⌉ = 16 tasks at a time. Any throttle from 16 up finishes, as long as the slots allow it; above 40 the throttle no longer matters, since the slots are what limits. The smallest throttle that meets the deadline is the kindest one to everyone else.",
        )
        .hint("How many 20-minute waves fit between 22:00 and 06:00? Then how many tasks must each wave hold?")
        .number(
            "wall",
            "The same array of 365 tasks of 20 minutes, with `--array=1-365%20` and 40 free slots. How many minutes from the first task's start to the last task's end?",
            380.0,
            "minutes",
            "The throttle, not the slots, limits: 20 at a time. ⌈365 ÷ 20⌉ = 19 waves (18 full waves of 20, and 5 tasks in the last), 19 × 20 = 380 minutes, 6 hours and 20 minutes: from 22:00 to 04:20.
\nNot 365 ÷ 20 × 20 = 365 minutes: the last wave of 5 tasks takes as long as a full one. And not 380 ÷ 2: the 40 slots would allow twice as many, but the throttle holds it to 20. In real life tasks differ in length and the waves blur, but the count of waves stays the first estimate.",
        )
        .hint("Count the waves: tasks ÷ tasks at a time, rounded up. Each wave is one task's 20 minutes.")
        .text(
            "**What you can do now**

- Say why a shared cluster space-shares whole cores, memory and GPUs for a stated time, where a laptop time-slices.
- Use Slurm's words: node, partition, job, job step, task.
- Write a batch script with `--partition`, `--nodes`, `--ntasks`, `--cpus-per-task`, `--mem` or `--mem-per-cpu`, `--gres`, `--time`, `--array` and `--dependency`, and work out the cores and memory it asks of each node.
- Tell a request Slurm refuses from one it accepts and never starts.
- Read a job's state, its pending reason and its `sacct` exit code, and say what to do about each.
- Compute what a job costs in LUMI's core-hours and GPU-hours, and what a node-exclusive partition charges for a small job.
- Compute the wall time of a job array with a throttle.

Next: who goes first.",
        )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-6)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// A time limit as Slurm writes it: `hh:mm:ss`, or `d-hh:mm:ss` from a
/// day up.
fn limit(minutes: u32) -> String {
    let (d, h, m) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    if d > 0 {
        format!("{d}-{h:02}:{m:02}:00")
    } else {
        format!("{h:02}:{m:02}:00")
    }
}

/// A number with at most one decimal and thin spaces in its thousands.
fn amount(value: f64) -> String {
    let tenths = (value * 10.0).round();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = (tenths / 10.0).trunc() as u128;
    let rest = tenths - (whole as f64) * 10.0;
    if rest.abs() < 0.5 {
        grouped(whole)
    } else {
        format!("{}.{}", grouped(whole), rest.round())
    }
}

// A batch script, and the allocation it asks of four nodes.

/// The shape of a partition's nodes in the script figure.
#[derive(Clone, Copy, Debug)]
struct Shape {
    name: &'static str,
    /// The prefix of its nodes' names.
    prefix: &'static str,
    cores: u32,
    /// GiB.
    mem: u32,
    gpus: u32,
    /// `MaxTime`, in minutes.
    max_time: u32,
}

const SHAPES: [Shape; 2] = [
    Shape {
        name: "small",
        prefix: "c",
        cores: 128,
        mem: 256,
        gpus: 0,
        max_time: 3 * 1440,
    },
    Shape {
        name: "small-g",
        prefix: "g",
        cores: 56,
        mem: 480,
        gpus: 8,
        max_time: 3 * 1440,
    },
];

/// The nodes of each partition in the figure.
const NODES: u32 = 4;
const TASK_STEPS: [u32; 8] = [1, 2, 4, 8, 16, 32, 64, 128];
/// CPUs a task: with 7, LUMI's most a GCD, and 56, a LUMI-G node's usable cores.
const CPU_STEPS: [u32; 10] = [1, 2, 4, 7, 8, 16, 32, 56, 64, 128];
/// Memory, GiB: a node's with `--mem`, a CPU's with `--mem-per-cpu`.
const MEM_STEPS: [u32; 14] = [1, 2, 4, 8, 16, 32, 64, 128, 240, 256, 480, 512, 600, 1024];
/// Time limits, minutes.
const TIME_STEPS: [u32; 9] = [30, 60, 240, 600, 720, 1440, 2880, 4320, 5760];

/// The lines of the script that can be changed, in order.
const LINES: [&str; 7] = ["part", "nodes", "ntasks", "cpus", "mem", "gpus", "time"];

/// What Slurm makes of a script.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Verdict {
    cpu: bool,
    mem: bool,
    gpu: bool,
    time: bool,
}

impl Verdict {
    /// Refused at submission.
    fn refused(self) -> bool {
        self.cpu || self.mem || self.gpu
    }

    fn fits(self) -> bool {
        !self.refused() && !self.time
    }
}

/// A batch script put together line by line.
#[derive(Clone, Debug)]
pub struct Script {
    part: usize,
    nodes: u32,
    tasks: usize,
    cpus: usize,
    mem: usize,
    per_cpu: bool,
    gpus: u32,
    time: usize,
}

impl Script {
    /// Starts as the nightly feature task: `small`, one task of 4 cores,
    /// 16 GiB, 30 minutes. `percpu` starts with `--mem-per-cpu`.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            part: 0,
            nodes: 1,
            tasks: 0,
            cpus: 2,
            mem: 4,
            per_cpu: spec.flag("percpu"),
            gpus: 0,
            time: 0,
        }
    }

    fn shape(&self) -> Shape {
        SHAPES[self.part]
    }

    fn ntasks(&self) -> u32 {
        TASK_STEPS[self.tasks]
    }

    fn cpus_per_task(&self) -> u32 {
        CPU_STEPS[self.cpus]
    }

    /// Tasks on the fullest node: spread evenly, rounded up.
    fn tasks_per_node(&self) -> u32 {
        self.ntasks().div_ceil(self.nodes)
    }

    fn cores_per_node(&self) -> u32 {
        self.tasks_per_node() * self.cpus_per_task()
    }

    /// GiB a node.
    fn mem_per_node(&self) -> u32 {
        if self.per_cpu {
            MEM_STEPS[self.mem] * self.cores_per_node()
        } else {
            MEM_STEPS[self.mem]
        }
    }

    fn minutes(&self) -> u32 {
        TIME_STEPS[self.time]
    }

    fn verdict(&self) -> Verdict {
        let shape = self.shape();
        Verdict {
            cpu: self.cores_per_node() > shape.cores,
            mem: self.mem_per_node() > shape.mem,
            gpu: self.gpus > shape.gpus,
            time: self.minutes() > shape.max_time,
        }
    }

    /// The smallest task step that gives every node a task.
    fn least_tasks(&self) -> usize {
        TASK_STEPS
            .iter()
            .position(|&t| t >= self.nodes)
            .unwrap_or(TASK_STEPS.len() - 1)
    }

    fn step(&mut self, line: &str, up: bool) {
        let bump = |at: &mut usize, len: usize| {
            if up && *at + 1 < len {
                *at += 1;
            } else if !up && *at > 0 {
                *at -= 1;
            }
        };
        match line {
            "part" => self.part = usize::from(up),
            "nodes" => {
                self.nodes = if up {
                    (self.nodes + 1).min(NODES)
                } else {
                    self.nodes.saturating_sub(1).max(1)
                };
                self.tasks = self.tasks.max(self.least_tasks());
            }
            "ntasks" => {
                bump(&mut self.tasks, TASK_STEPS.len());
                self.tasks = self.tasks.max(self.least_tasks());
            }
            "cpus" => bump(&mut self.cpus, CPU_STEPS.len()),
            "mem" => bump(&mut self.mem, MEM_STEPS.len()),
            "gpus" => {
                self.gpus = if up {
                    (self.gpus + 1).min(8)
                } else {
                    self.gpus.saturating_sub(1)
                };
            }
            "time" => bump(&mut self.time, TIME_STEPS.len()),
            _ => {}
        }
    }

    /// The text of a script line.
    fn line(&self, line: &str) -> String {
        match line {
            "part" => format!("#SBATCH --partition={}", self.shape().name),
            "nodes" => format!("#SBATCH --nodes={}", self.nodes),
            "ntasks" => format!("#SBATCH --ntasks={}", self.ntasks()),
            "cpus" => format!("#SBATCH --cpus-per-task={}", self.cpus_per_task()),
            "mem" if self.per_cpu => format!("#SBATCH --mem-per-cpu={}G", MEM_STEPS[self.mem]),
            "mem" => format!("#SBATCH --mem={}G", MEM_STEPS[self.mem]),
            "gpus" if self.gpus == 0 => "(no GPUs asked for)".to_owned(),
            "gpus" => format!("#SBATCH --gres=gpu:{}", self.gpus),
            "time" => format!("#SBATCH --time={}", limit(self.minutes())),
            _ => String::new(),
        }
    }

    /// Why Slurm refuses or holds the script, in words.
    fn why(&self) -> String {
        let shape = self.shape();
        let v = self.verdict();
        if v.cpu {
            format!(
                "no node of {} has {} cores; each has {}",
                shape.name,
                self.cores_per_node(),
                shape.cores
            )
        } else if v.mem {
            format!(
                "no node of {} has {} GiB; each has {}",
                shape.name,
                self.mem_per_node(),
                shape.mem
            )
        } else if v.gpu {
            if shape.gpus == 0 {
                format!("the nodes of {} have no GPUs", shape.name)
            } else {
                format!(
                    "no node of {} has {} GPUs; each has {}",
                    shape.name, self.gpus, shape.gpus
                )
            }
        } else if v.time {
            format!(
                "{} is over {}'s MaxTime of {}",
                limit(self.minutes()),
                shape.name,
                limit(shape.max_time)
            )
        } else {
            String::new()
        }
    }
}

impl Figure for Script {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let shape = self.shape();
        let v = self.verdict();
        svg.text((6.0, 16.0), "lf-small lf-mono lf-muted", "#!/bin/bash");
        for (i, line) in LINES.iter().enumerate() {
            let y = 22.0 + 18.0 * i as f64;
            let bad = match *line {
                "cpus" | "ntasks" => v.cpu,
                "mem" => v.mem,
                "gpus" => v.gpu,
                "time" => v.time,
                _ => false,
            };
            let class = if bad {
                "lf-small lf-mono lf-bad"
            } else if *line == "gpus" && self.gpus == 0 {
                "lf-small lf-mono lf-muted"
            } else {
                "lf-small lf-mono"
            };
            svg.text((6.0, y + 12.0), class, &self.line(line));
            for (x, up, sign) in [(330.0, false, "\u{2212}"), (364.0, true, "+")] {
                let id = format!("{}:{line}", if up { "up" } else { "dn" });
                let label = format!("{} {line}", if up { "Raise" } else { "Lower" });
                svg.hit(&id, &label, |s| {
                    s.rect((x, y, 30.0, 15.0), 3.0, "lf-bit");
                    s.text((x + 15.0, y + 11.5), "lf-mid lf-small", sign);
                });
            }
        }
        svg.text(
            (6.0, 162.0),
            "lf-small lf-mono lf-muted",
            "srun python job.py",
        );
        // The four nodes of the partition.
        let per_node = (self.cores_per_node(), self.mem_per_node(), self.gpus);
        for n in 0..NODES {
            let x = 4.0 + 99.0 * f64::from(n);
            let y = 174.0;
            let used = n < self.nodes && !v.refused();
            svg.rect(
                (x, y, 94.0, 108.0),
                4.0,
                if used { "lf-box lf-chosen" } else { "lf-box" },
            );
            svg.text(
                (x + 6.0, y + 15.0),
                "lf-small lf-bold",
                &format!("{}{}", shape.prefix, n + 1),
            );
            svg.text(
                (x + 88.0, y + 15.0),
                "lf-end lf-small lf-muted",
                if used { "job" } else { "idle" },
            );
            let bars = [
                ("cores", per_node.0, shape.cores, "lf-c1", v.cpu),
                ("GiB", per_node.1, shape.mem, "lf-c2", v.mem),
            ];
            for (b, (what, ask, have, class, bad)) in bars.into_iter().enumerate() {
                let by = y + 22.0 + 28.0 * b as f64;
                let shown = if used || (n == 0 && v.refused()) {
                    ask
                } else {
                    0
                };
                svg.text(
                    (x + 6.0, by + 10.0),
                    if bad && n == 0 {
                        "lf-small lf-bad"
                    } else {
                        "lf-small"
                    },
                    &format!("{shown}/{have} {what}"),
                );
                svg.rect((x + 6.0, by + 14.0, 82.0, 8.0), 2.0, "lf-box");
                if shown > 0 {
                    let share = (f64::from(shown) / f64::from(have)).min(1.0);
                    let fill = if bad { "lf-fill-bad" } else { class };
                    svg.rect((x + 6.0, by + 14.0, 82.0 * share, 8.0), 2.0, fill);
                }
            }
            let gy = y + 78.0;
            if shape.gpus == 0 {
                svg.text(
                    (x + 6.0, gy + 10.0),
                    if v.gpu && n == 0 {
                        "lf-small lf-bad"
                    } else {
                        "lf-small lf-muted"
                    },
                    "no GPUs",
                );
            } else {
                let shown = if used || (n == 0 && v.refused()) {
                    self.gpus
                } else {
                    0
                };
                svg.text(
                    (x + 6.0, gy + 10.0),
                    if v.gpu && n == 0 {
                        "lf-small lf-bad"
                    } else {
                        "lf-small"
                    },
                    &format!("{shown}/{} GPUs", shape.gpus),
                );
                for g in 0..shape.gpus {
                    let class = if g < shown { "lf-c3" } else { "lf-box" };
                    svg.rect(
                        (x + 6.0 + 10.4 * f64::from(g), gy + 14.0, 8.8, 8.0),
                        1.5,
                        class,
                    );
                }
            }
        }
        let (first, second, class) = if v.refused() {
            (
                "Refused: Batch job submission failed:".to_owned(),
                "Requested node configuration is not available".to_owned(),
                "lf-small lf-bad",
            )
        } else if v.time {
            (
                "Accepted, and PENDING for good: reason PartitionTimeLimit".to_owned(),
                format!("({})", self.why()),
                "lf-small lf-warn",
            )
        } else {
            (
                format!(
                    "Accepted: {} of {}, {} cores and {} GiB on each",
                    if self.nodes == 1 {
                        "1 node".to_owned()
                    } else {
                        format!("{} nodes", self.nodes)
                    },
                    shape.name,
                    self.cores_per_node(),
                    self.mem_per_node()
                ),
                format!("{} GPUs a node, for {}", self.gpus, limit(self.minutes())),
                "lf-small lf-good",
            )
        };
        svg.text((6.0, 298.0), class, &first);
        svg.text((6.0, 314.0), class, &second);
        if v.refused() {
            svg.text((6.0, 330.0), "lf-small", &format!("({})", self.why()));
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "memas",
                "Memory as",
                &["--mem", "--mem-per-cpu"],
                usize::from(self.per_cpu),
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(line) = action.hit("up:") {
            self.step(line, true);
        }
        if let Some(line) = action.hit("dn:") {
            self.step(line, false);
        }
        if let Some(o) = action.picked("memas") {
            self.per_cpu = o == 1;
        }
        if action.pressed() == Some("reset") {
            *self = Self::new(&fig("job-script"));
        }
    }

    fn readout(&self) -> String {
        let shape = self.shape();
        let v = self.verdict();
        let ask = format!(
            "The script asks {} of {} for {} of {} cores each, which is {} cores, {} GiB and {} GPUs on each node, for {}",
            if self.nodes == 1 {
                "1 node".to_owned()
            } else {
                format!("{} nodes", self.nodes)
            },
            shape.name,
            if self.ntasks() == 1 {
                "1 task".to_owned()
            } else {
                format!("{} tasks", self.ntasks())
            },
            self.cpus_per_task(),
            self.cores_per_node(),
            self.mem_per_node(),
            self.gpus,
            limit(self.minutes())
        );
        if v.refused() {
            format!(
                "{ask}; sbatch refuses it with \"Requested node configuration is not available\", because {}.",
                self.why()
            )
        } else if v.time {
            format!(
                "{ask}; it is accepted but stays PENDING with the reason PartitionTimeLimit, because {}.",
                self.why()
            )
        } else {
            format!(
                "{ask}; it fits, each node having {} cores, {} GiB and {} GPUs.",
                shape.cores, shape.mem, shape.gpus
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let v = self.verdict();
        all_wanted(goal, |key, want| match key {
            "part" => want == self.shape().name,
            "nodes" => is(want, f64::from(self.nodes)),
            "gpus" => is(want, f64::from(self.gpus)),
            "mem" => is(want, f64::from(self.mem_per_node())),
            "cores" => is(want, f64::from(self.cores_per_node())),
            "fits" => flag(want, v.fits()),
            "refused" => flag(want, v.refused()),
            "memfail" => flag(want, v.mem),
            "cpufail" => flag(want, v.cpu),
            "gpufail" => flag(want, v.gpu),
            "timefail" => flag(want, v.time),
            _ => false,
        })
    }
}

// One job's life through Slurm's states.

/// How a job ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Completed,
    Failed,
    Cancelled,
    Timeout,
    Oom,
    NodeFail,
}

impl End {
    const ALL: [Self; 6] = [
        Self::Completed,
        Self::Failed,
        Self::Cancelled,
        Self::Timeout,
        Self::Oom,
        Self::NodeFail,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Completed => "COMPLETED",
            Self::Failed => "FAILED",
            Self::Cancelled => "CANCELLED",
            Self::Timeout => "TIMEOUT",
            Self::Oom => "OUT_OF_MEMORY",
            Self::NodeFail => "NODE_FAIL",
        }
    }

    /// `sacct`'s ExitCode, status:signal, as the 26.11 source sets it.
    fn exit_code(self) -> &'static str {
        match self {
            Self::Completed | Self::Cancelled | Self::Timeout => "0:0",
            Self::Failed | Self::NodeFail => "1:0",
            Self::Oom => "0:125",
        }
    }

    /// The event that ends a running job this way: its hit id, its label
    /// and the minute of the run it happens at (the model's times).
    fn event(self) -> (&'static str, &'static str, u32) {
        match self {
            Self::Completed => ("ok", "script exits 0", 40),
            Self::Failed => ("exit1", "script exits 1", 40),
            Self::Cancelled => ("scancel", "scancel", 15),
            Self::Timeout => ("limit", "time limit passes", 60),
            Self::Oom => ("oom", "memory runs out", 12),
            Self::NodeFail => ("node", "its node fails", 25),
        }
    }
}

/// Where the job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Draft,
    Pending,
    Running,
    Completing(End),
    Done(End),
}

/// The time limit in the model, minutes.
const LIMIT: u32 = 60;
/// The job's id in the model.
const JOB_ID: u32 = 4242;
/// Log lines shown.
const LOG_LINES: usize = 5;

/// One job, from submission to its end.
#[derive(Clone, Debug)]
pub struct States {
    stage: Stage,
    /// Minutes of the current run.
    clock: u32,
    no_requeue: bool,
    /// Runs that ended in NODE_FAIL and were requeued.
    requeued: u32,
    log: Vec<String>,
}

impl States {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            stage: Stage::Draft,
            clock: 0,
            no_requeue: spec.flag("norequeue"),
            requeued: 0,
            log: vec!["$ sbatch job.sh  (not yet)".to_owned()],
        }
    }

    fn state_name(&self) -> &'static str {
        match self.stage {
            Stage::Draft => "not submitted",
            Stage::Pending => "PENDING",
            Stage::Running => "RUNNING",
            Stage::Completing(_) => "COMPLETING",
            Stage::Done(end) => end.name(),
        }
    }

    /// The events that can happen now: hit id and label.
    fn events(&self) -> Vec<(&'static str, &'static str)> {
        match self.stage {
            Stage::Draft => vec![("submit", "sbatch job.sh")],
            Stage::Pending => vec![("free", "a node frees"), ("scancel", "scancel")],
            Stage::Running => End::ALL
                .iter()
                .map(|e| {
                    let (id, label, _) = e.event();
                    (id, label)
                })
                .collect(),
            Stage::Completing(_) => vec![("clean", "node cleaned")],
            Stage::Done(_) => Vec::new(),
        }
    }

    fn say(&mut self, line: String) {
        self.log.push(line);
        if self.log.len() > LOG_LINES {
            self.log.remove(0);
        }
    }

    fn sacct(end: End, minutes: u32) -> String {
        format!(
            "sacct: {JOB_ID} {} {} {}",
            end.name(),
            end.exit_code(),
            limit(minutes)
        )
    }

    fn event(&mut self, id: &str) {
        match (self.stage, id) {
            (Stage::Draft, "submit") => {
                self.stage = Stage::Pending;
                self.log.clear();
                self.say(format!("Submitted batch job {JOB_ID}"));
                self.say(format!("squeue: {JOB_ID} PD (Resources)"));
            }
            (Stage::Pending, "free") => {
                self.stage = Stage::Running;
                self.clock = 0;
                self.say(format!("node c3 frees: {JOB_ID} R on c3"));
            }
            (Stage::Pending, "scancel") => {
                self.stage = Stage::Done(End::Cancelled);
                self.say(format!("$ scancel {JOB_ID}  (while pending)"));
                self.say(Self::sacct(End::Cancelled, 0));
            }
            (Stage::Running, _) => {
                let Some(end) = End::ALL.into_iter().find(|e| e.event().0 == id) else {
                    return;
                };
                let at = end.event().2;
                self.clock = at;
                let what = match end {
                    End::Completed => "the script exits 0".to_owned(),
                    End::Failed => "the script exits 1".to_owned(),
                    End::Cancelled => format!("scancel {JOB_ID}"),
                    End::Timeout => "limit: SIGTERM, 30 s, SIGKILL".to_owned(),
                    End::Oom => "the kernel kills it: out of memory".to_owned(),
                    End::NodeFail => "node c3 stops answering".to_owned(),
                };
                self.say(format!("{}: {what}", limit(at)));
                if end == End::NodeFail && !self.no_requeue {
                    self.requeued += 1;
                    self.stage = Stage::Pending;
                    self.say(format!("{} (requeued)", Self::sacct(end, at)));
                    self.say(format!("squeue: {JOB_ID} PD again, from the start"));
                } else {
                    self.stage = Stage::Completing(end);
                    self.say(format!("squeue: {JOB_ID} CG"));
                }
            }
            (Stage::Completing(end), "clean") => {
                self.stage = Stage::Done(end);
                self.say(Self::sacct(end, self.clock));
            }
            _ => {}
        }
    }
}

impl Figure for States {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let now = self.state_name();
        let box_class = |name: &str| {
            if name == now {
                ("lf-on", "lf-on-ink")
            } else {
                ("lf-box", "")
            }
        };
        // The way through: not submitted, PENDING, RUNNING, COMPLETING.
        let path = ["not submitted", "PENDING", "RUNNING", "COMPLETING"];
        for (i, name) in path.iter().enumerate() {
            let x = 4.0 + 100.0 * i as f64;
            let (shape, ink) = box_class(name);
            svg.rect((x, 6.0, 88.0, 26.0), 4.0, shape);
            svg.text(
                (x + 44.0, 23.0),
                &format!("lf-mid lf-small lf-bold {ink}"),
                name,
            );
            if i > 0 {
                svg.arrow((x - 11.0, 19.0), (x - 1.0, 19.0), "lf-line");
            }
        }
        svg.text(
            (4.0, 50.0),
            "lf-small lf-muted",
            "and then it ends in one of:",
        );
        for (i, end) in End::ALL.iter().enumerate() {
            let x = 4.0 + 133.0 * (i % 3) as f64;
            let y = 58.0 + 30.0 * (i / 3) as f64;
            let (shape, ink) = box_class(end.name());
            svg.rect((x, y, 124.0, 24.0), 4.0, shape);
            svg.text(
                (x + 62.0, y + 16.0),
                &format!("lf-mid lf-small lf-bold {ink}"),
                end.name(),
            );
        }
        // The clock.
        let clock = match self.stage {
            Stage::Draft | Stage::Pending => {
                format!("not running; a run may last {} (--time)", limit(LIMIT))
            }
            _ => format!("ran {} of its {} limit", limit(self.clock), limit(LIMIT)),
        };
        svg.text((4.0, 134.0), "lf-small", &clock);
        if self.requeued > 0 {
            svg.text(
                (396.0, 134.0),
                "lf-end lf-small lf-warn",
                &format!("requeued {}×", self.requeued),
            );
        }
        // What can happen now.
        let events = self.events();
        svg.text(
            (4.0, 156.0),
            "lf-small lf-bold",
            if events.is_empty() {
                "The job is over: press Start again."
            } else {
                "What happens next (press one):"
            },
        );
        for (i, (id, label)) in events.iter().enumerate() {
            let x = 4.0 + 133.0 * (i % 3) as f64;
            let y = 164.0 + 28.0 * (i / 3) as f64;
            svg.hit(&format!("ev:{id}"), label, |s| {
                s.rect((x, y, 124.0, 22.0), 4.0, "lf-bit");
                s.text((x + 62.0, y + 15.0), "lf-mid lf-small", label);
            });
        }
        // The log.
        svg.line((4.0, 226.0), (396.0, 226.0), "lf-rule");
        for (i, line) in self.log.iter().enumerate() {
            svg.text((6.0, 244.0 + 17.0 * i as f64), "lf-small lf-mono", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("norequeue", "--no-requeue", self.no_requeue),
            button("reset", "Start again", self.stage != Stage::Draft),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(id) = action.hit("ev:") {
            self.event(id);
        }
        match action.pressed() {
            Some("norequeue") => self.no_requeue = !self.no_requeue,
            Some("reset") => {
                let keep = self.no_requeue;
                *self = Self::new(&fig("job-states"));
                self.no_requeue = keep;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let requeued = if self.requeued == 0 {
            String::new()
        } else {
            format!(
                " It was requeued {} after a node failure.",
                if self.requeued == 1 {
                    "once".to_owned()
                } else {
                    format!("{} times", self.requeued)
                }
            )
        };
        let now = match self.stage {
            Stage::Draft => "The job is not submitted yet.".to_owned(),
            Stage::Pending => {
                "The job is PENDING with the reason Resources, waiting for a node.".to_owned()
            }
            Stage::Running => format!(
                "The job is RUNNING, at {} of its {} limit.",
                limit(self.clock),
                limit(LIMIT)
            ),
            Stage::Completing(end) => format!(
                "The job is COMPLETING after {} and will end as {}.",
                limit(self.clock),
                end.name()
            ),
            Stage::Done(end) => format!(
                "The job ended as {} after {}, and sacct shows ExitCode {}.",
                end.name(),
                limit(self.clock),
                end.exit_code()
            ),
        };
        format!("{now}{requeued}")
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "state" => want == self.state_name(),
            "requeued" => is(want, f64::from(self.requeued)),
            "norequeue" => flag(want, self.no_requeue),
            _ => false,
        })
    }
}

// A request billed under LUMI's rules.

/// LUMI's billing rules for four partitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    Standard,
    Small,
    StandardG,
    SmallG,
}

impl Rule {
    const ALL: [Self; 4] = [Self::Standard, Self::Small, Self::StandardG, Self::SmallG];

    fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Small => "small",
            Self::StandardG => "standard-g",
            Self::SmallG => "small-g",
        }
    }

    fn exclusive(self) -> bool {
        matches!(self, Self::Standard | Self::StandardG)
    }

    fn gpu(self) -> bool {
        matches!(self, Self::StandardG | Self::SmallG)
    }

    fn unit(self) -> &'static str {
        if self.gpu() {
            "GPU-hours"
        } else {
            "core-hours"
        }
    }

    fn formula(self) -> &'static str {
        match self {
            Self::Standard => "core-h = nodes × 128 × h",
            Self::Small => "core-h = max(cores, ⌈mem/2⌉) × h",
            Self::StandardG => "GPU-h = nodes × 4 × h",
            Self::SmallG => "GPU-h = max(⌈cores/8⌉, ⌈mem/64⌉, GCDs) × h × 0.5",
        }
    }
}

/// A request: cores, memory in G, GCDs and minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Request {
    cores: u32,
    mem: u32,
    gcds: u32,
    minutes: u32,
}

/// What a request is billed under a rule.
#[derive(Clone, Debug, PartialEq)]
struct Bill {
    /// The terms of the rule's maximum (or its node count), with names.
    terms: Vec<(&'static str, u32)>,
    /// Which term is the largest.
    largest: usize,
    billed: f64,
    used: f64,
}

impl Bill {
    fn of(rule: Rule, r: Request) -> Self {
        let hours = f64::from(r.minutes) / 60.0;
        let largest_of = |terms: &[(&'static str, u32)]| {
            let mut best = 0;
            for (i, t) in terms.iter().enumerate() {
                if t.1 > terms[best].1 {
                    best = i;
                }
            }
            best
        };
        let terms: Vec<(&'static str, u32)> = match rule {
            Rule::Standard => vec![
                ("nodes for the cores", r.cores.div_ceil(128).max(1)),
                ("nodes for the memory", r.mem.div_ceil(256)),
            ],
            Rule::Small => vec![("cores", r.cores), ("2 G slices", r.mem.div_ceil(2))],
            Rule::StandardG => vec![
                ("nodes for the GCDs", r.gcds.div_ceil(8).max(1)),
                ("nodes for the cores", r.cores.div_ceil(64)),
                ("nodes for the memory", r.mem.div_ceil(512)),
            ],
            Rule::SmallG => vec![
                ("8-core slices", r.cores.div_ceil(8)),
                ("64 G slices", r.mem.div_ceil(64)),
                ("GCDs", r.gcds),
            ],
        };
        let largest = largest_of(&terms);
        let top = f64::from(terms[largest].1);
        let billed = match rule {
            Rule::Standard => top * 128.0 * hours,
            Rule::Small => top * hours,
            Rule::StandardG => top * 4.0 * hours,
            Rule::SmallG => top * hours * 0.5,
        };
        let used = if rule.gpu() {
            f64::from(r.gcds) * 0.5 * hours
        } else {
            f64::from(r.cores) * hours
        };
        Self {
            terms,
            largest,
            billed,
            used,
        }
    }

    /// Billed over used, when anything is used.
    fn ratio(&self) -> Option<f64> {
        (self.used > 0.0).then(|| self.billed / self.used)
    }
}

/// One request and the bill for it under a rule the reader picks.
#[derive(Clone, Debug)]
pub struct Cost {
    rule: Rule,
    req: Request,
}

impl Cost {
    /// Starts as one task of the nightly build on `small`: 4 cores,
    /// 16 G, 20 minutes.
    pub fn new(spec: &FigureSpec) -> Self {
        let rule = Rule::ALL
            .into_iter()
            .find(|r| r.name() == spec.text("rule", "small"))
            .unwrap_or(Rule::Small);
        Self {
            rule,
            req: Request {
                cores: 4,
                mem: 16,
                gcds: 0,
                minutes: 20,
            },
        }
    }

    fn bill(&self) -> Bill {
        Bill::of(self.rule, self.req)
    }
}

/// A duration as people say it: "20 min", "10 h", "2 h 30 min".
fn span(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

impl Figure for Cost {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let bill = self.bill();
        let rule = self.rule;
        svg.text(
            (6.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{}: allocated {}",
                rule.name(),
                if rule.exclusive() {
                    "by node, whole nodes billed"
                } else {
                    "by resources"
                }
            ),
        );
        svg.text((6.0, 34.0), "lf-small lf-mono", rule.formula());
        // The terms of the rule.
        let top = bill.terms.iter().map(|t| t.1).max().unwrap_or(1).max(1);
        for (i, (name, value)) in bill.terms.iter().enumerate() {
            let y = 46.0 + 24.0 * i as f64;
            let largest = i == bill.largest;
            svg.text(
                (6.0, y + 13.0),
                if largest {
                    "lf-small lf-bold"
                } else {
                    "lf-small"
                },
                name,
            );
            let w = 180.0 * f64::from(*value) / f64::from(top);
            svg.rect((150.0, y + 3.0, 180.0, 13.0), 2.0, "lf-box");
            if *value > 0 {
                svg.rect(
                    (150.0, y + 3.0, w.max(2.0), 13.0),
                    2.0,
                    if largest { "lf-fill-accent" } else { "lf-c4" },
                );
            }
            svg.text(
                (394.0, y + 13.0),
                if largest {
                    "lf-end lf-small lf-bold"
                } else {
                    "lf-end lf-small"
                },
                &format!("{value}{}", if largest { " max" } else { "" }),
            );
        }
        // Used against billed.
        let y0 = 128.0;
        svg.line((4.0, y0 - 6.0), (396.0, y0 - 6.0), "lf-rule");
        let scale = bill.billed.max(bill.used).max(1e-9);
        for (i, (name, value, class)) in [
            ("used", bill.used, "lf-c2"),
            ("billed", bill.billed, "lf-c5"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = y0 + 26.0 * i as f64;
            svg.text((6.0, y + 13.0), "lf-small lf-bold", name);
            svg.rect((60.0, y + 3.0, 210.0, 13.0), 2.0, "lf-box");
            if value > 0.0 {
                svg.rect(
                    (60.0, y + 3.0, (210.0 * value / scale).max(2.0), 13.0),
                    2.0,
                    class,
                );
            }
            svg.text(
                (394.0, y + 13.0),
                "lf-end lf-small",
                &format!("{} {}", amount(value), rule.unit()),
            );
        }
        let ratio = match bill.ratio() {
            Some(r) => format!("billed ÷ used = {}", amount(r)),
            None => "the job uses no GPU here, and pays anyway".to_owned(),
        };
        svg.text((6.0, 196.0), "lf-small", &ratio);
        if !rule.gpu() && self.req.gcds > 0 {
            svg.text(
                (394.0, 196.0),
                "lf-end lf-small lf-warn",
                "LUMI-C has no GPUs",
            );
        }
        // The request.
        svg.line((4.0, 208.0), (396.0, 208.0), "lf-rule");
        svg.text(
            (6.0, 228.0),
            "lf-small lf-mono",
            &format!(
                "--cpus-per-task={} --mem={}G --time={}",
                self.req.cores,
                self.req.mem,
                limit(self.req.minutes)
            ),
        );
        svg.text(
            (6.0, 254.0),
            "lf-small lf-mono",
            &format!("--gpus={}", self.req.gcds),
        );
        svg.text(
            (80.0, 254.0),
            "lf-small lf-muted",
            "(GPUs on LUMI-G count GCDs)",
        );
        for (x, up, sign) in [(330.0, false, "\u{2212}"), (364.0, true, "+")] {
            let id = if up { "gcd:up" } else { "gcd:dn" };
            let label = if up { "One more GCD" } else { "One GCD fewer" };
            svg.hit(id, label, |s| {
                s.rect((x, 241.0, 30.0, 18.0), 3.0, "lf-bit");
                s.text((x + 15.0, 254.0), "lf-mid lf-small", sign);
            });
        }
        svg.text(
            (6.0, 284.0),
            "lf-small lf-muted",
            &format!("for {}", span(self.req.minutes)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "rule",
                "Partition",
                &["standard", "small", "standard-g", "small-g"],
                Rule::ALL.iter().position(|r| *r == self.rule).unwrap_or(1),
            ),
            slider(
                "cores",
                "Cores",
                (1.0, 256.0, 1.0),
                f64::from(self.req.cores),
                self.req.cores.to_string(),
            ),
            slider(
                "mem",
                "Memory (G)",
                (1.0, 1024.0, 1.0),
                f64::from(self.req.mem),
                format!("{} G", self.req.mem),
            ),
            slider(
                "minutes",
                "Time",
                (10.0, 2880.0, 10.0),
                f64::from(self.req.minutes),
                span(self.req.minutes),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("rule") {
            self.rule = Rule::ALL[i.min(Rule::ALL.len() - 1)];
        }
        if let Some(v) = action.set("cores") {
            self.req.cores = stop(v, 1, 256);
        }
        if let Some(v) = action.set("mem") {
            self.req.mem = stop(v, 1, 1024);
        }
        if let Some(v) = action.set("minutes") {
            self.req.minutes = stop(v / 10.0, 1, 288) * 10;
        }
        match action.hit("gcd:") {
            Some("up") => self.req.gcds = (self.req.gcds + 1).min(32),
            Some("dn") => self.req.gcds = self.req.gcds.saturating_sub(1),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let bill = self.bill();
        let (name, value) = bill.terms[bill.largest];
        let ratio = match bill.ratio() {
            Some(r) => format!("{} times what it uses", amount(r)),
            None => "although it uses no GPU".to_owned(),
        };
        format!(
            "On {}, {} cores, {} G and {} GCDs for {} are billed {} {}, set by the {name} ({value}), which is {ratio}.",
            self.rule.name(),
            self.req.cores,
            self.req.mem,
            self.req.gcds,
            span(self.req.minutes),
            amount(bill.billed),
            self.rule.unit(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let bill = self.bill();
        all_wanted(goal, |key, want| match key {
            "rule" => want == self.rule.name(),
            "exclusive" => flag(want, self.rule.exclusive()),
            "ratio" => bill.ratio().is_some_and(|r| is(want, r)),
            "memsets" => flag(
                want,
                bill.terms[bill.largest].0.ends_with("G slices")
                    && bill
                        .terms
                        .iter()
                        .filter(|t| t.1 == bill.terms[bill.largest].1)
                        .count()
                        == 1,
            ),
            "billed" => is(want, bill.billed),
            _ => false,
        })
    }
}

// A job array over one night.

/// The array's tasks.
const TASKS: u32 = 365;
/// One task's run, minutes (the model's).
const TASK_MINUTES: u32 = 20;
/// Minutes from 22:00 to 06:00.
const NIGHT: u32 = 480;
/// Minutes the chart shows: 22:00 to 08:00.
const SHOWN: u32 = 600;
/// Minutes a tick moves the clock.
const TICK: u32 = 10;

/// The array's progress under a throttle and a number of free slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Night {
    /// Tasks at a time.
    width: u32,
}

impl Night {
    fn new(throttle: u32, slots: u32) -> Self {
        Self {
            width: throttle.min(slots).max(1),
        }
    }

    fn waves(self) -> u32 {
        TASKS.div_ceil(self.width)
    }

    /// Minutes from the first start to the last end.
    fn makespan(self) -> u32 {
        self.waves() * TASK_MINUTES
    }

    fn done(self, t: u32) -> u32 {
        ((t / TASK_MINUTES) * self.width).min(TASKS)
    }

    fn running(self, t: u32) -> u32 {
        if t >= self.makespan() {
            0
        } else {
            self.width.min(TASKS - self.done(t))
        }
    }

    fn waiting(self, t: u32) -> u32 {
        TASKS - self.done(t) - self.running(t)
    }

    fn in_time(self) -> bool {
        self.makespan() <= NIGHT
    }
}

/// A clock time `minutes` after 22:00.
fn clock(minutes: u32) -> String {
    let at = (22 * 60 + minutes) % 1440;
    format!("{:02}:{:02}", at / 60, at % 60)
}

/// A job array of 365 tasks through one night.
#[derive(Clone, Debug)]
pub struct Array {
    throttle: u32,
    slots: u32,
    t: u32,
    playing: bool,
}

impl Array {
    pub fn new(spec: &FigureSpec) -> Self {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let whole =
            |name: &str, default: i64, max: i64| spec.whole(name, default).clamp(1, max) as u32;
        Self {
            throttle: whole("throttle", 8, 64),
            slots: whole("slots", 40, 64),
            t: 0,
            playing: false,
        }
    }

    fn night(&self) -> Night {
        Night::new(self.throttle, self.slots)
    }

    fn smallest(&self) -> bool {
        self.night().in_time()
            && (self.throttle == 1 || !Night::new(self.throttle - 1, self.slots).in_time())
    }
}

impl Figure for Array {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let night = self.night();
        let (x0, x1, y0, y1) = (34.0, 394.0, 30.0, 190.0);
        let px = |t: u32| x0 + (x1 - x0) * f64::from(t) / f64::from(SHOWN);
        let top = 64.0;
        let py = |n: u32| y1 - (y1 - y0) * f64::from(n) / top;
        svg.text(
            (4.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "tasks running: {} at a time (throttle %{}, {} slots)",
                night.width, self.throttle, self.slots
            ),
        );
        svg.line((x0, y1), (x1, y1), "lf-line");
        svg.line((x0, y0), (x0, y1), "lf-line");
        for n in [0, 16, 32, 48, 64] {
            svg.text(
                (x0 - 4.0, py(n) + 4.0),
                "lf-end lf-tiny lf-muted",
                &n.to_string(),
            );
        }
        // Each wave as a bar: the whole plan before the night starts, and
        // up to the clock while it plays.
        let upto = if self.t == 0 { SHOWN } else { self.t };
        for w in 0..night.waves() {
            let start = w * TASK_MINUTES;
            if start >= upto.min(SHOWN) {
                break;
            }
            let n = night.running(start);
            let end = (start + TASK_MINUTES).min(upto).min(SHOWN);
            svg.rect(
                (px(start), py(n), px(end) - px(start) - 0.5, y1 - py(n)),
                0.5,
                "lf-c1",
            );
        }
        // The deadline and the clock.
        svg.line(
            (px(NIGHT), y0 - 6.0),
            (px(NIGHT), y1),
            "lf-bad-line lf-dash",
        );
        svg.text((px(NIGHT), y0 - 10.0), "lf-mid lf-small lf-bad", "06:00");
        if self.t > 0 && self.t < SHOWN {
            svg.line((px(self.t), y0), (px(self.t), y1), "lf-accent-line");
        }
        for h in [0, 120, 240, 360, 480] {
            svg.text((px(h), y1 + 14.0), "lf-mid lf-tiny", &clock(h));
        }
        let at = self.t.min(SHOWN);
        svg.text(
            (4.0, 228.0),
            "lf-small",
            &format!(
                "at {}: {} running, {} waiting, {} done",
                clock(at),
                night.running(at),
                night.waiting(at),
                night.done(at)
            ),
        );
        let end = night.makespan();
        svg.text(
            (4.0, 250.0),
            if night.in_time() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "{} waves of {TASK_MINUTES} min: the last task ends at {}, {}",
                night.waves(),
                clock(end),
                if night.in_time() {
                    "in time"
                } else {
                    "too late"
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "throttle",
                "Throttle %k",
                (1.0, 64.0, 1.0),
                f64::from(self.throttle),
                format!("%{}", self.throttle),
            ),
            slider(
                "slots",
                "Free slots",
                (8.0, 64.0, 1.0),
                f64::from(self.slots),
                self.slots.to_string(),
            ),
            button("play", if self.playing { "Pause" } else { "Play" }, true),
            button("rewind", "Back to 22:00", self.t > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("throttle") {
            self.throttle = stop(v, 1, 64);
        }
        if let Some(v) = action.set("slots") {
            self.slots = stop(v, 8, 64);
        }
        match action {
            Action::Press(id) if id == "play" => {
                if self.t >= self.night().makespan().min(SHOWN) {
                    self.t = 0;
                }
                self.playing = !self.playing;
            }
            Action::Press(id) if id == "rewind" => {
                self.t = 0;
                self.playing = false;
            }
            Action::Tick if self.playing => {
                self.t = (self.t + TICK).min(SHOWN);
                if self.t >= self.night().makespan().min(SHOWN) {
                    self.playing = false;
                }
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let night = self.night();
        format!(
            "With a throttle of {} and {} free slots, {} tasks run at a time in {} waves of {} minutes, so the last of the {} tasks ends at {}, {} for 06:00.",
            self.throttle,
            self.slots,
            night.width,
            night.waves(),
            TASK_MINUTES,
            TASKS,
            clock(night.makespan()),
            if night.in_time() {
                "in time"
            } else {
                "too late"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let night = self.night();
        all_wanted(goal, |key, want| match key {
            "throttle" => is(want, f64::from(self.throttle)),
            "slots" => is(want, f64::from(self.slots)),
            "intime" => flag(want, night.in_time()),
            "smallest" => flag(want, self.smallest()),
            "makespan" => is(want, f64::from(night.makespan())),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        self.playing.then_some(250)
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer as Asked, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("schedulers.jobs.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Asked::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let q = question(lesson, key);
        let Asked::Goal { goal } = &q.answer else {
            panic!("{key} is not a goal");
        };
        let spec = q.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    /// Press a script line's − or + `n` times.
    fn bump(f: &mut dyn Figure, line: &str, up: bool, n: usize) {
        for _ in 0..n {
            f.act(&hit(&format!("{}:{line}", if up { "up" } else { "dn" })));
        }
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = jobs();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{} steps", steps.len());
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Goal { .. }))
            .count();
        assert_eq!(goals, 5);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Number { .. }))
            .count();
        assert_eq!(numbers, 3);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three text steps in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(
                    matches!(steps.get(i + 1), Some(Step::Question(_))),
                    "the figure at {i} is not followed by a question"
                );
            }
            let words = match step {
                Step::Text { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Do { body } => body.clone(),
            };
            assert!(!words.contains('\u{2014}'), "an em dash at {i}");
        }
        let figures: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["job-script", "job-states", "job-cost", "job-array"]
        );
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: who goes first."));
        assert!(!lesson.summary.contains('`') && !lesson.title.contains('`'));
    }

    #[test]
    fn time_limits_are_written_as_slurm_writes_them() {
        assert_eq!(limit(30), "00:30:00");
        assert_eq!(limit(600), "10:00:00");
        assert_eq!(limit(1440), "1-00:00:00");
        assert_eq!(limit(4320), "3-00:00:00");
        assert_eq!(limit(1530), "1-01:30:00");
        assert_eq!(amount(973.333), "973.3");
        assert_eq!(amount(24576.0), "24\u{202f}576");
        assert_eq!(span(20), "20 min");
        assert_eq!(span(150), "2 h 30 min");
        assert_eq!(clock(0), "22:00");
        assert_eq!(clock(460), "05:40");
    }

    #[test]
    fn the_script_starts_as_the_nightly_task_and_fits() {
        let f = Script::new(&fig("job-script"));
        assert!(f.reached("part=small&nodes=1&cores=4&mem=16&gpus=0&fits=1"));
        assert_eq!(f.minutes(), 30);
        let drawn = picture(&f);
        for line in [
            "#SBATCH --partition=small",
            "#SBATCH --cpus-per-task=4",
            "#SBATCH --mem=16G",
            "#SBATCH --time=00:30:00",
            "4/128 cores",
            "16/256 GiB",
            "no GPUs",
            "c4",
        ] {
            assert!(drawn.contains(line), "{line}");
        }
        assert!(told(&f).contains("it fits"));
    }

    #[test]
    fn the_fine_tune_fits_one_gpu_node() {
        let lesson = jobs();
        let (mut f, wanted) = goal(&lesson, "finetune");
        assert!(!f.reached(&wanted));
        // GPUs on small are refused.
        bump(f.as_mut(), "gpus", true, 4);
        assert!(f.reached("gpufail=1&refused=1"));
        assert!(told(f.as_ref()).contains("the nodes of small have no GPUs"));
        assert!(picture(f.as_ref()).contains("Requested node configuration is not available"));
        // The script of the lesson: small-g, 4 tasks of 7 cores, 240G, 12 h.
        bump(f.as_mut(), "part", true, 1);
        bump(f.as_mut(), "ntasks", true, 2);
        bump(f.as_mut(), "cpus", true, 1);
        bump(f.as_mut(), "mem", true, 4);
        bump(f.as_mut(), "time", true, 4);
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        assert!(f.reached("cores=28&mem=240"));
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("#SBATCH --cpus-per-task=7"));
        assert!(drawn.contains("#SBATCH --mem=240G"));
        assert!(drawn.contains("#SBATCH --gres=gpu:4"));
        assert!(drawn.contains("#SBATCH --time=12:00:00"));
        assert!(drawn.contains("4/8 GPUs"));
        assert!(drawn.contains("28/56 cores"));
        assert!(drawn.contains("240/480 GiB"));
        // Half a node: a second such job fits beside it at 7 cores and
        // 60 a GCD, and not at 8 cores and 64.
        let g = SHAPES[1];
        assert!(2 * 28 <= g.cores && 2 * 240 <= g.mem);
        assert!(2 * 32 > g.cores && 2 * 256 > g.mem);
        // Too much time: accepted, and pending for good.
        bump(f.as_mut(), "time", true, 4);
        assert!(f.reached("timefail=1&refused=0&fits=0"));
        assert!(told(f.as_ref()).contains("PartitionTimeLimit"));
        // Two nodes with --gres=gpu:4 is 4 on each, and no longer one node.
        bump(f.as_mut(), "time", false, 4);
        bump(f.as_mut(), "nodes", true, 1);
        assert!(f.reached("gpus=4&nodes=2&fits=1&cores=14") && !f.reached(&wanted));
    }

    #[test]
    fn too_much_memory_is_refused() {
        let lesson = jobs();
        let (mut f, wanted) = goal(&lesson, "toomuch");
        assert!(!f.reached(&wanted));
        bump(f.as_mut(), "mem", true, 5);
        assert!(f.reached("mem=256&fits=1"));
        bump(f.as_mut(), "mem", true, 1);
        assert!(f.reached(&wanted));
        assert!(told(f.as_ref()).contains("no node of small has 480 GiB; each has 256"));
        // Per CPU: it grows with the cores.
        let mut g = Script::new(&fig("job-script"));
        g.act(&choose("memas", 1));
        bump(&mut g, "mem", false, 4);
        bump(&mut g, "mem", true, 3);
        assert!(g.reached("mem=32&cores=4"));
        bump(&mut g, "cpus", true, 5);
        assert!(g.reached("cores=56&mem=448&memfail=1"));
        // Too many cores a node is the CPU message.
        let mut h = Script::new(&fig("job-script"));
        bump(&mut h, "ntasks", true, 1);
        bump(&mut h, "cpus", true, 7);
        assert!(h.reached("cpufail=1&cores=256"));
    }

    #[test]
    fn memory_per_cpu_is_cpus_times_the_amount() {
        let lesson = jobs();
        let mut f = Script::new(&fig("job-script").set("percpu", 1));
        // 4 tasks of 8 CPUs at 2G a CPU.
        bump(&mut f, "ntasks", true, 2);
        bump(&mut f, "cpus", true, 2);
        assert_eq!(f.line("cpus"), "#SBATCH --cpus-per-task=8");
        bump(&mut f, "mem", false, 3);
        assert_eq!(f.line("mem"), "#SBATCH --mem-per-cpu=2G");
        assert_eq!(f.cores_per_node(), 32);
        assert_eq!(f64::from(f.mem_per_node()), asked(&lesson, "permem"));
        // Tasks never drop below one a node.
        bump(&mut f, "nodes", true, 3);
        assert_eq!(f.ntasks(), 4);
        bump(&mut f, "ntasks", false, 3);
        assert_eq!(f.ntasks(), 4);
        assert_eq!(f.tasks_per_node(), 1);
    }

    #[test]
    fn a_job_times_out() {
        let lesson = jobs();
        let (mut f, wanted) = goal(&lesson, "timeout");
        assert!(!f.reached(&wanted) && f.reached("state=not submitted"));
        f.act(&hit("ev:submit"));
        assert!(f.reached("state=PENDING"));
        assert!(picture(f.as_ref()).contains("Submitted batch job 4242"));
        f.act(&hit("ev:free"));
        assert!(f.reached("state=RUNNING"));
        f.act(&hit("ev:limit"));
        assert!(f.reached("state=COMPLETING") && !f.reached(&wanted));
        f.act(&hit("ev:clean"));
        assert!(f.reached(&wanted));
        assert!(told(f.as_ref()).contains("TIMEOUT after 01:00:00, and sacct shows ExitCode 0:0"));
        assert!(picture(f.as_ref()).contains("sacct: 4242 TIMEOUT 0:0 01:00:00"));
    }

    #[test]
    fn every_end_has_its_exit_code() {
        let codes: Vec<(&str, &str)> = End::ALL.iter().map(|e| (e.name(), e.exit_code())).collect();
        assert_eq!(
            codes,
            [
                ("COMPLETED", "0:0"),
                ("FAILED", "1:0"),
                ("CANCELLED", "0:0"),
                ("TIMEOUT", "0:0"),
                ("OUT_OF_MEMORY", "0:125"),
                ("NODE_FAIL", "1:0"),
            ]
        );
        for end in End::ALL {
            let mut f = States::new(&fig("job-states").set("norequeue", 1));
            for id in ["ev:submit", "ev:free"] {
                f.act(&hit(id));
            }
            f.act(&hit(&format!("ev:{}", end.event().0)));
            f.act(&hit("ev:clean"));
            assert!(f.reached(&format!("state={}", end.name())), "{end:?}");
            assert!(told(&f).contains(end.exit_code()));
        }
        // Out of memory, the outline's second end.
        let mut f = States::new(&fig("job-states"));
        for id in ["ev:submit", "ev:free", "ev:oom", "ev:clean"] {
            f.act(&hit(id));
        }
        assert!(f.reached("state=OUT_OF_MEMORY"));
        // Cancelled while pending skips RUNNING.
        let mut f = States::new(&fig("job-states"));
        f.act(&hit("ev:submit"));
        f.act(&hit("ev:scancel"));
        assert!(f.reached("state=CANCELLED"));
        // Events that do not belong to a state do nothing.
        f.act(&hit("ev:free"));
        assert!(f.reached("state=CANCELLED"));
        f.act(&press("reset"));
        assert!(f.reached("state=not submitted"));
    }

    #[test]
    fn a_failed_node_requeues_by_default() {
        let mut f = States::new(&fig("job-states"));
        for id in ["ev:submit", "ev:free", "ev:node"] {
            f.act(&hit(id));
        }
        assert!(f.reached("state=PENDING&requeued=1"));
        let drawn = picture(&f);
        assert!(drawn.contains("sacct: 4242 NODE_FAIL 1:0 00:25:00 (requeued)"));
        assert!(told(&f).contains("requeued once"));
        // It runs again and can finish.
        for id in ["ev:free", "ev:ok", "ev:clean"] {
            f.act(&hit(id));
        }
        assert!(f.reached("state=COMPLETED&requeued=1"));
        // With --no-requeue, NODE_FAIL is the end.
        let mut g = States::new(&fig("job-states"));
        g.act(&press("norequeue"));
        for id in ["ev:submit", "ev:free", "ev:node", "ev:clean"] {
            g.act(&hit(id));
        }
        assert!(g.reached("state=NODE_FAIL&requeued=0&norequeue=1"));
        // The log keeps its last lines only.
        assert!(g.log.len() <= LOG_LINES);
    }

    #[test]
    fn lumi_bills_by_its_own_rules() {
        let r = |cores, mem, gcds, minutes| Request {
            cores,
            mem,
            gcds,
            minutes,
        };
        // LUMI's own examples.
        let b = Bill::of(Rule::Standard, r(16 * 128, 16 * 200, 0, 12 * 60));
        assert!((b.billed - 24_576.0).abs() < 1e-9);
        assert!((Bill::of(Rule::Small, r(4, 8, 0, 1440)).billed - 96.0).abs() < 1e-9);
        assert!((Bill::of(Rule::Small, r(4, 32, 0, 1440)).billed - 384.0).abs() < 1e-9);
        assert!((Bill::of(Rule::StandardG, r(1, 1, 32, 1440)).billed - 384.0).abs() < 1e-9);
        assert!((Bill::of(Rule::SmallG, r(1, 1, 2, 1440)).billed - 24.0).abs() < 1e-9);
        assert!((Bill::of(Rule::SmallG, r(1, 128, 1, 1440)).billed - 24.0).abs() < 1e-9);
        // The fine-tune of the text.
        let fine = r(28, 240, 4, 600);
        assert!((Bill::of(Rule::SmallG, fine).billed - 20.0).abs() < 1e-9);
        assert!((Bill::of(Rule::StandardG, fine).billed - 40.0).abs() < 1e-9);
        // The nightly build: memory sets the bill.
        let task = Bill::of(Rule::Small, r(4, 16, 0, 20));
        assert_eq!(task.terms[task.largest], ("2 G slices", 8));
        let night = 365.0 * task.billed;
        let lesson = jobs();
        assert!((night - asked(&lesson, "nightly")).abs() < 0.05);
        let half = 365.0 * Bill::of(Rule::Small, r(4, 8, 0, 20)).billed;
        assert!((half - 486.7).abs() < 0.05);
        let whole = 365.0 * Bill::of(Rule::Standard, r(4, 16, 0, 20)).billed;
        assert!((whole - 15_573.3).abs() < 0.05);
        assert!((whole / night - 16.0).abs() < 1e-9);
    }

    #[test]
    fn a_small_job_pays_eightfold_on_a_whole_node() {
        let lesson = jobs();
        let (mut f, wanted) = goal(&lesson, "eightfold");
        assert!(!f.reached(&wanted));
        assert!(f.reached("rule=small&memsets=1&ratio=2"));
        let said = told(f.as_ref());
        assert!(
            said.contains("billed 2.7 core-hours, set by the 2 G slices (8)"),
            "{said}"
        );
        f.act(&choose("rule", 0));
        f.act(&set("cores", 16.0));
        assert!(f.reached(&wanted));
        assert!(picture(f.as_ref()).contains("billed ÷ used = 8"));
        // On standard-g, one GCD.
        f.act(&choose("rule", 2));
        assert!(!f.reached(&wanted));
        f.act(&hit("gcd:up"));
        assert!(f.reached(&wanted));
        // small-g with no GCD uses nothing and pays anyway.
        f.act(&choose("rule", 3));
        f.act(&hit("gcd:dn"));
        assert!(picture(f.as_ref()).contains("uses no GPU"));
        // Time moves in steps of ten minutes.
        f.act(&set("minutes", 604.0));
        assert_eq!(f.controls().len(), 4);
        assert!(told(f.as_ref()).contains("for 10 h"));
    }

    #[test]
    fn the_array_needs_sixteen_at_a_time() {
        let lesson = jobs();
        let (mut f, wanted) = goal(&lesson, "throttle");
        assert!(!f.reached(&wanted));
        let hits: Vec<u32> = (1..=64)
            .filter(|k| {
                f.act(&set("throttle", f64::from(*k)));
                f.reached(&wanted)
            })
            .collect();
        assert_eq!(hits, [16]);
        assert_eq!(Night::new(16, 40).makespan(), 460);
        assert_eq!(Night::new(15, 40).makespan(), 500);
        assert_eq!(clock(Night::new(15, 40).makespan()), "06:20");
        // The slots cap the throttle.
        assert_eq!(Night::new(64, 40), Night::new(40, 40));
        // Too few slots: nothing finishes.
        f.act(&set("slots", 8.0));
        assert!(!f.reached("intime=1"));
    }

    #[test]
    fn the_array_runs_in_waves() {
        let lesson = jobs();
        let n = Night::new(20, 40);
        assert_eq!(n.waves(), 19);
        assert_eq!(f64::from(n.makespan()), asked(&lesson, "wall"));
        assert_eq!(clock(n.makespan()), "04:20");
        assert_eq!(n.running(0), 20);
        assert_eq!(n.running(360), 5);
        assert_eq!(n.done(380), 365);
        assert_eq!(n.running(380), 0);
        for t in (0..=600).step_by(10) {
            assert_eq!(n.done(t) + n.running(t) + n.waiting(t), TASKS);
        }
        // Played, it stops by itself at the last end.
        let mut f = Array::new(&fig("job-array").set("throttle", 20));
        assert!(f.reached("makespan=380"));
        f.act(&press("play"));
        assert!(f.ticking().is_some());
        let mut ticks = 0;
        while f.ticking().is_some() && ticks < 100 {
            f.act(&Action::Tick);
            ticks += 1;
        }
        assert_eq!(f.t, 380);
        assert_eq!(ticks, 38);
        let said = told(&f);
        assert!(said.contains("19 waves of 20 minutes"), "{said}");
        assert!(said.contains("ends at 04:20, in time"), "{said}");
        let drawn = picture(&f);
        assert!(drawn.contains("at 04:20: 0 running, 0 waiting, 365 done"));
        assert!(drawn.contains("06:00"));
        f.act(&press("rewind"));
        assert_eq!(f.t, 0);
    }
}
