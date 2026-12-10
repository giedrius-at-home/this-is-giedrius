//! Lesson 3: resources: cores, memory, GPUs, cgroups.
//!
//! Its figures: the course's jobs packed onto two nodes by `cons_tres`'s
//! rules, with the cores and GPUs memory strands; a job's tasks placed on
//! the sockets of a node under `--distribution`, `--cpu-bind` and
//! `--gpu-bind`; the cgroup v2 tree Slurm builds for two jobs, with a
//! step's memory raised until the kernel reclaims and then kills; and one
//! GPU shared by four jobs as a whole GPU, as shards, as shards with
//! device memory enforced, and through MPS.
//!
//! Slurm's rules, defaults and messages are from the documentation of
//! Slurm 26.11 (`slurm.conf`, `cgroup.conf`, `cgroup_v2`, `gres`, `srun`,
//! `sbatch`, `sacct`) and from the source at tag `slurm-26-11-0-1`
//! (`src/plugins/task/cgroup/task_cgroup_memory.c`,
//! `src/plugins/cgroup/v2/cgroup_v2.c`, `contribs/seff/seff`), read on
//! 9 December 2026. LUMI's hardware is from docs.lumi-supercomputer.eu as
//! read the same day. Nothing of Slurm runs on the machine this was
//! written on; the cgroup runs in the text (`systemd-run`, `taskset`) did
//! run there, on Linux 7.0 with cgroup v2.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![resources()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "res-pack" => Box::new(Pack::new(spec)),
        "res-bind" => Box::new(Bind::new(spec)),
        "res-tree" => Box::new(Tree::new(spec)),
        "res-share" => Box::new(Share::new(spec)),
        _ => return None,
    })
}

// The numbers of the text.

/// Tasks of `cores` and `mem` GiB a node of `node_cores` and `node_mem`
/// GiB holds: the smaller of the two counts.
fn per_node(node_cores: u32, node_mem: u32, cores: u32, mem: u32) -> u32 {
    (node_cores / cores).min(node_mem / mem)
}

/// CPUs a job gets for `cpus` asked under `CR_Core` on cores of
/// `threads` threads: rounded up to whole cores.
fn cpus_allocated(cpus: u32, threads: u32) -> u32 {
    cpus.div_ceil(threads) * threads
}

/// `memory.max` for a request of `mib` MiB, as `task_cgroup_memory.c`
/// computes it: MiB to bytes, times `AllowedRAMSpace` percent (a C
/// `float`), cut to a whole number, and kept between `MinRAMSpace`
/// (30 MiB) and `MaxRAMPercent` (100%) of the node's `RealMemory`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn limit_bytes(mib: u64, allowed: f32, real_mib: u64) -> u64 {
    let percent = |mb: u64, p: f32| ((mb * 1024 * 1024) as f64 * (f64::from(p) / 100.0)) as u64;
    let bytes = percent(mib, allowed);
    let min = 30 * 1024 * 1024;
    let max = percent(real_mib, 100.0);
    bytes.clamp(min, max)
}

/// `seff`'s CPU efficiency, in per cent: CPU time over cores × wall time.
fn cpu_efficiency(total_cpu_min: f64, elapsed_min: f64, cpus: f64) -> f64 {
    total_cpu_min / (elapsed_min * cpus) * 100.0
}

/// `seff`'s memory efficiency, in per cent: the step's memory (the sum of
/// its tasks' peaks; for one task, its `MaxRSS`) over the memory allocated.
fn mem_efficiency(max_rss: f64, alloc: f64) -> f64 {
    max_rss / alloc * 100.0
}

/// The model node of the res-tree figure: 256 GiB of `RealMemory`.
const TREE_REAL_MIB: u64 = 256 * 1024;

#[allow(clippy::too_many_lines)]
fn resources() -> Lesson {
    let tasks = per_node(128, 256, 4, 16);
    let idle = 128 - tasks * 4;
    let cpus = cpus_allocated(3, 2);
    let max16 = limit_bytes(16 * 1024, 100.0, TREE_REAL_MIB);
    let max105 = limit_bytes(16 * 1024, 105.0, TREE_REAL_MIB);
    let cpu_eff = cpu_efficiency(52.0, 20.0, 4.0);
    let mem_eff = mem_efficiency(5.6, 16.0);
    Lesson::new("schedulers", "resources", "Resources: cores, memory, GPUs, cgroups", 30)
        .summary("Work out what a job is given on a node, its cores, threads, memory and GPUs and where they sit, read the cgroup files that hold it to that, say why it was killed or slowed, and measure what it really used.")
        .text(
            r##"
*Priority, fair share and backfill* decided when a job starts. This lesson is about what it gets when it does, and how it is held to it: which cores, how much memory, which GPUs, and what happens when the program wants more.

On a node, the choosing is done by Slurm's **select plugin**. Slurm 26.11's default, from `slurm.conf`, is `SelectType=select/cons_tres`: "The resources (cores, memory, GPUs and all other trackable resources) within a node are individually allocated as consumable resources." And "By default SelectType=select/cons_tres uses CR_Core_Memory, which allocates cores to jobs while considering their memory consumption." So several jobs share a node, each holding its own cores and its own memory, and a node is full as soon as *either* runs out. The `_Memory` matters: without it, the page warns, "two jobs requesting all the memory of a node can run at the same time."

Two words you will see everywhere. A **TRES**, a trackable resource, is anything Slurm counts for a job: `cpu`, `mem`, `node`, `billing`, `gres/gpu`. `sacct -o ReqTRES,AllocTRES` shows what a job asked for and what it got, as lists such as `cpu=4,mem=16G,node=1`. A **GRES**, a generic resource, is a resource Slurm does not know by itself and must be told about: GPUs above all, and the two ways of sharing one, MPS and shards, at the end of this lesson.
"##,
        )
        .text(
            r##"
A node tells Slurm what it has in two files. In `slurm.conf`, a line for the GPU nodes of the course's model partition `small-g` (the 56 cores and memory a LUMI-G node leaves to jobs, "480 GB of the 512 GB" in LUMI's words, here read as Slurm's 480G, and 8 GPUs) could read (**not run**, and not LUMI's own configuration, which is not public):

```
GresTypes=gpu
NodeName=g[1-4] CPUs=56 RealMemory=491520 Gres=gpu:8
```

`GresTypes` names the kinds of GRES the cluster manages; "No generic resources are managed by default." `RealMemory` is in MiB (480 × 1024). `Gres=gpu:8` says how many. Which GPU is which device file, and which cores sit nearest to it, goes in `gres.conf` on the node, where one line can do it all:

```
AutoDetect=nvml
```

From `gres.html`: with `AutoDetect`, "configuration details will automatically be filled in for any system-detected GPU", "though the Gres= line in slurm.conf is still required in order to tell slurmctld how many GRES to expect". `nvml` needs NVIDIA's management library "installed on the node and found during Slurm configuration": a Slurm built without it cannot use it. (AMD GPUs, such as LUMI's, use `rsmi`, or `amd`, new in 26.11, which reads the kernel driver directly.)

The figure packs the course's jobs onto two nodes of the shapes the first lesson used, by these rules: a job starts on a node only if the node has its cores, its memory and its GPUs free, all three.
"##,
        )
        .figure(
            fig("res-pack"),
            "Two nodes as a model of `cons_tres` with `CR_Core_Memory`: c1 with 128 cores and 256 GiB, g1 with 56 cores, 480 GiB and 8 GPUs, the shapes of LUMI's `small` and `small-g` nodes as the first lesson modelled them. The queue holds the course's jobs, with the model's sizes. Press a job, then a node: it starts there if the node has its cores, memory and GPUs free, and the line at the bottom says why not if it has not. **--exclusive** makes the next start take the whole node's cores and GPUs, but only the memory it asked for.",
        )
        .goal(
            "stranded",
            "Bring the nodes to a state in which a waiting job cannot start anywhere, although a node it could run on has at least half its cores idle.",
            fig("res-pack"),
            "stranded=1",
            "Start three or four sweep trials on g1. Four take 4 × 7 = 28 cores, 4 × 90 = 360 GiB and 4 GPUs, and leave 28 cores, 120 GiB and 4 GPUs. The fine-tune asks for exactly 28 cores and 4 GPUs, which g1 has, and 240 GiB, which it has not; c1 has no GPUs. Half of g1's cores and half its GPUs sit idle, and the fine-tune waits with the reason `Resources`. Three trials already do it: they leave 35 cores, 210 GiB and 5 GPUs, still 30 GiB short.
\nThis is memory **stranding** cores, the most common way a shared node is wasted. Nothing is wrong with the scheduler: the trials asked for about 12.9 GiB a core (90 ÷ 7) on a node that has about 8.6 (480 ÷ 56). A request in proportion to the node leaves no such remainder: LUMI's billing page asks for \"at most 7 CPU cores and 60 GB of memory for each GCD\", and four trials of 60 GB would have left the fine-tune its 240. Try also the preprocess job on c1: 16 cores and 200 GiB leave 112 cores that only small-memory jobs can use.",
        )
        .hint("Which job needs the GPU node, and what does it need besides GPUs? Fill g1 with something memory-hungry first.")
        .number(
            "idle",
            "The nightly feature tasks, 4 cores and 16 GiB each, are the only jobs on a c1 node (128 cores, 256 GiB). How many of its cores stay idle when it holds as many tasks as it can?",
            f64::from(idle),
            "cores",
            &format!(
                "{idle}. By cores the node holds 128 ÷ 4 = 32 tasks; by memory 256 ÷ 16 = {tasks}. The smaller count wins, so {tasks} tasks use {} cores and all 256 GiB, and {idle} cores wait for a job that needs almost no memory.
\nThe usual fix is not a bigger node but an honest request: if a task really peaks at 6 GiB, `--mem=8G` lets 32 tasks fit, and every core works. The end of this lesson shows how to find the peak.",
                tasks * 4
            ),
        )
        .hint("Count the tasks the node holds by cores, then by memory. Which count is the real one?")
        .text(
            r##"
What is a CPU? On the node line, `Sockets`, `CoresPerSocket` and `ThreadsPerCore` describe the hardware, and "If CPUs is omitted, its default will be set equal to the product of Boards, Sockets, CoresPerSocket, and ThreadsPerCore." A Slurm **CPU** is a logical processor: on a node with hyper-threads, one thread. A LUMI-C node, in LUMI's words, "contains 2 sockets", and "Each socket has 64 physical cores and each core has 2 logical threads": 2 × 64 × 2 = 256 CPUs, if the node line counts threads.

But Slurm hands out cores, not threads. `ThreadsPerCore` on the 26.11 page: "Slurm can allocate resources to jobs down to the resolution of a core." And `CR_Core`, which `CR_Core_Memory` follows: "On nodes with hyper-threads, each thread is counted as a CPU to satisfy a job's resource requirement, but multiple jobs are not allocated threads on the same core. The count of CPUs allocated to a job is rounded up to account for every CPU on an allocated core, which may also impact total allocated memory if it is derived from --mem-per-cpu."

So `--cpus-per-task=4` on such a node is 4 threads on 2 cores, not 4 cores. The `sbatch` page shows the rounding, on cores of two threads (the documentation's example, abridged, **not run**):

```
$ salloc -n3 --mem-per-cpu=100
$ sacct -j $SLURM_JOB_ID -X -o jobid%7,reqtres%35,alloctres%35
  17199     billing=3,cpu=3,mem=300M,node=1     billing=4,cpu=4,mem=400M,node=1
```

Three CPUs asked, two whole cores given: 4 CPUs, and 4 × 100 MiB of memory. With `--threads-per-core=1` (or `--hint=nomultithread`) each task gets a core of its own and uses one thread of it; the same page shows `cpu=6` and `mem=300M`, since "those threads will not be included in the memory per CPU calculation". For numerical code, whose threads fight over one core's arithmetic units, that is often the faster choice.
"##,
        )
        .number(
            "threadmem",
            "A node has cores of two threads and uses `CR_Core_Memory`. A job asks for `--ntasks=1 --cpus-per-task=3 --mem-per-cpu=2G`. How many GiB of memory does it get?",
            f64::from(cpus * 2),
            "GiB",
            &format!(
                "{}. Three CPUs are three threads, which need two cores; Slurm rounds up to every CPU on those cores, {cpus}, and `--mem-per-cpu` counts them all: {cpus} × 2 = {} GiB.
\nThe tempting 6 GiB is the request as written. The rounding is why an odd `--cpus-per-task` on a hyper-threaded node wastes a thread, and why `--mem-per-cpu` can give more than you computed. `sacct`'s `AllocTRES` always shows what was given.",
                cpus * 2,
                cpus * 2
            ),
        )
        .hint("How many whole cores do 3 threads need, and how many CPUs are on those cores?")
        .text(
            r##"
**Where the cores are.** A node of two sockets is two NUMA nodes, each with its own memory channels, as *Memory bandwidth and why more cores stop helping* showed; a GPU, too, hangs off one socket's PCIe lanes. A task whose cores, memory and GPU are on the same socket avoids the link between the sockets on every transfer. Slurm places tasks in two steps:

- **Distribution**: `srun --distribution=block:cyclic` (or `-m`). The part after the colon "controls the distribution of allocated CPUs across sockets for binding to tasks". The default there is `cyclic`: task 0 on socket 0, task 1 on socket 1, and so on, round robin, and "Tasks requiring more than one CPU will have all of those CPUs allocated on a single socket if possible". `block` fills socket 0 before it uses socket 1.
- **Binding**: `--cpu-bind` pins each task to its CPUs, "Used only when the task/affinity plugin is enabled". Without the option, if no default is configured and the step's sockets, cores or threads equal tasks × CPUs per task, "the tasks will by default be bound to the appropriate resources (auto binding)"; `--cpu-bind=none` turns it off and lets the kernel move each task to any core it may use: the job's cores if `ConstrainCores` fences them, otherwise any core of the node.

GPUs are told their neighbours in `gres.conf`, filled in by `AutoDetect` or by hand, as in `gres.html`'s example `Name=gpu Type=gp100 File=/dev/nvidia0 Cores=0,1`. `--gpu-bind=closest` then binds "each task to the gres(s) which are closest". Without a GPU binding every task sees every GPU of the step, and the program picks one; PyTorch code usually takes its local rank, `cuda:{LOCAL_RANK}`, whether or not that GPU is near.

On LUMI-G this is a real concern: its page says "there is no direct correspondence between the numbering of the NUMA nodes and the numbering of the GPUs (GCDs)": `rocm-smi` puts GPUs 0 and 1 on NUMA node 3 and GPUs 4 and 5 on node 0. So LUMI recommends `--cpu-bind=map_cpu:49,57,17,25,1,9,33,41` for one rank per GCD, so that "rank 0 and 1 are assigned to NUMA node 3, close to GPUs 0 and 1".
"##,
        )
        .figure(
            fig("res-bind"),
            "A model node: two sockets of 8 cores (0 to 7 and 8 to 15), each its own NUMA node, and one GPU on each, as `gres.conf` would say with `Cores=0-7` and `Cores=8-15`. The job holds the whole node; its step runs 2, 4 or 8 tasks of 2 CPUs. A task without a GPU binding is drawn using GPU (rank mod 2), as code that picks `cuda:{LOCAL_RANK % n}` does. The model's rules are the `srun` page's: block fills socket 0 first, cyclic alternates sockets; `closest` binds a bound task to the GPU of its socket.",
        )
        .goal(
            "beside",
            "Run 4 tasks with every task bound beside the GPU it uses, and both GPUs in use.",
            fig("res-bind"),
            "tasks=4&beside=1&idle=0",
            "Two answers, and the first is the default. With `--distribution=block:cyclic` and `--cpu-bind=cores`, tasks 0 and 2 go to socket 0 and tasks 1 and 3 to socket 1; code that picks `cuda:{LOCAL_RANK % 2}` uses GPU 0 for tasks 0 and 2 and GPU 1 for 1 and 3: all beside. With `--gpu-bind=closest` it also holds, now by Slurm's doing rather than by luck.
\nThe traps. `block` puts all 4 tasks on socket 0: with `--gpu-bind=closest` they all bind GPU 0 and GPU 1 idles; without it, tasks 1 and 3 drive GPU 1 across the socket link. And `--cpu-bind=none` lets the kernel move a task to any core, so no placement is promised at all.",
        )
        .hint("Start from Slurm's default distribution across sockets. Then make sure each task stays where it was put.")
        .text(
            r##"
**Holding a job to its allocation** is a separate matter from choosing it, and it is off until a site turns it on. In `slurm.conf`, `TaskPlugin` is "Unset by default", and its note: "It is recommended to stack task/cgroup,task/affinity together when configuring TaskPlugin, and setting ConstrainCores=yes in cgroup.conf. This setup uses the task/affinity plugin for setting the cpu mask for tasks and uses the task/cgroup plugin to fence tasks into the allocated cpus."

The fences are in `cgroup.conf`, and every one of them defaults to `no` in 26.11. `CgroupPlugin` is `autodetect` (and "cgroup/v1 plugin is deprecated and no new features will be added to it"). The page's example turns on four:

```
# Slurm cgroup support configuration file.
ConstrainCores=yes
ConstrainDevices=yes
ConstrainRAMSpace=yes
ConstrainSwapSpace=yes
```

- `ConstrainCores`: "constrain allowed cores to the subset of allocated resources", with the cpuset controller.
- `ConstrainRAMSpace`: "constrain the job's RAM usage by setting the hard memory limit to the allocated memory * AllowedRAMSpace"; `AllowedRAMSpace` is a percentage, 100 by default. "CR_*_Memory must be set in slurm.conf for this parameter to take any effect."
- `ConstrainSwapSpace`: the same for swap, with `AllowedSwapSpace` (0 by default: RAM and swap together are held to `AllowedRAMSpace`).
- `ConstrainDevices`: "constrain the job's allowed devices based on GRES allocated resources". cgroup v2 has no device files, so slurmstepd attaches eBPF programs to the job's, steps' and tasks' cgroups; "The only devices that are managed are the ones described in the gres.conf file."
"##,
        )
        .text(&format!(
            r##"
The tree is the one *What a container is made of* built by hand, under a scope of slurmstepd's own. From `cgroup_v2.html`, the documentation's example (abridged, **not run**):

```
CGroup: /system.slice/slurmstepd.scope
        ├─s5K1KKYAYG5D00
        │ ├─step_0
        │ │ ├─slurm
        │ │ │ └─113630 slurmstepd: [3385.0]
        │ │ └─user
        │ │   └─task_0
        │ │     └─113635 /usr/bin/sleep 123
        │ ├─step_extern
        │ └─step_interactive
        └─system
```

Each job is a directory, named since 26.05 by its **SLUID**; `CgroupJobIdPaths=yes` names it `job_123` instead, as before. Each step is a directory under it, with `slurm` for slurmstepd and `user/task_N` for your processes. The limits are files in these directories: `cpuset.cpus.effective` for the cores, `memory.max` for the memory, set on the job's directory and again on each step's `user` directory (never per task).

`task_cgroup_memory.c` computes `memory.max` from the request in MiB: `(mb * 1024 * 1024) * (percent / 100.0)`, with `percent` the `AllowedRAMSpace`, cut to a whole number and kept between `MinRAMSpace` (30 MiB) and `MaxRAMPercent` of the node's `RealMemory` (100%). `--mem=16G` is 16 384 MiB, and its `memory.max` is {} bytes.

What follows a breach is the kernel's, as in the container lesson: reclaim, then the OOM killer inside the group. Slurm reads `oom_kill` from the step's and the job's `memory.events`, and its source logs `Detected 1 oom_kill event in StepId=4242.0. Some of the step tasks have been OOM Killed.` By default the kernel kills one process of the group (usually the largest), and the step's other processes run on; `cgroup.conf` says "the step itself will keep running". `--oom-kill-step` (or `TaskPluginParam=OOMKillStep`) makes slurmstepd set the step's `memory.oom.group`, and the whole step dies together. The step ends `OUT_OF_MEMORY`, the state the first lesson met. One more thing that is Slurm's: with `jobacct_gather/cgroup`, the plugin "provides cgroup's memory.current value", not the RSS of `/proc`, and "the file cache (active_file and inactive_file in memory.stat) is counted toward RSS and MaxRSS unless JobAcctGatherParams=no_file_cache is set". A job that reads a large Parquet file shows a large `MaxRSS`.
"##,
            grouped(u128::from(max16))
        ))
        .number(
            "memmax",
            "A site sets `ConstrainRAMSpace=yes` and `AllowedRAMSpace=105`. A job asks for `--mem=16G` on a node with plenty of `RealMemory`. What number of bytes does Slurm write to the job's `memory.max`?",
            max105 as f64,
            "bytes",
            &format!(
                "{}. 16G is 16 384 MiB, which is 16 384 × 1 048 576 = {} bytes; times 105/100 is {}.2, and the source keeps the whole part.
\n`AllowedRAMSpace` above 100 is a cushion: the job is killed only at 5% over its request. The `cgroup.conf` page warns that it \"may cause system Out of Memory (OOM) events as it allows job/step to allocate more memory than configured to the nodes\": the scheduler still counts 16 GiB for the job, so the node's jobs together may use more than the node has.",
                grouped(u128::from(max105)),
                grouped(u128::from(max16)),
                grouped(u128::from(max105))
            ),
        )
        .hint("Turn 16G into MiB, then bytes (× 1 048 576), then take 105%.")
        .figure(
            fig("res-tree"),
            "A node's cgroup tree as a model, with `CgroupJobIdPaths=yes` so the jobs read `job_4242` and `job_4243`. Job 4242 is a nightly feature task, `--mem=16G` on cores 0 to 3; its batch step holds 0.25 GiB, and its step 0, the Python program, the anonymous memory and the page cache you set. Job 4243, an evaluation with `--mem=32G` on cores 4 to 11, holds 20 GiB. The files show what the kernel would hold after the step ran: cache is reclaimed down to the limit first; if anonymous memory alone passes it, step 0's Python process, the largest, is killed. The toggle switches `ConstrainRAMSpace`, with `ConstrainSwapSpace` off throughout. Sizes are the model's; the limit is computed as Slurm's source does. The node has no swap.",
        )
        .goal(
            "oomone",
            "Get step 0 of job 4242 killed by the OOM killer while job 4243 runs on untouched.",
            fig("res-tree"),
            "killed=1&other=1",
            "Raise step 0's anonymous memory to 16 GiB with `AllowedRAMSpace` at 100. With the batch step's 0.25 GiB the job needs 16.25 GiB of memory that cannot be dropped, more than `memory.max`, so the kernel kills the Python process in its cgroup. `oom_kill` goes to 1 in step 0's `memory.events` and in the job's, which counts its children's events. Step 4242.0 ends `OUT_OF_MEMORY`; job 4243 never notices, because the limit and the kill both stayed inside job 4242's directory.
\nSet `AllowedRAMSpace=105` and the same step survives: 16.25 GiB is under 16.8. Switch `ConstrainRAMSpace` off, with `ConstrainSwapSpace` off as well, and nothing stops it at all: `memory.max` reads `max`, and the job takes memory the scheduler thinks is free for others.",
        )
        .hint("What can the kernel not reclaim? Make that alone larger than the limit.")
        .goal(
            "saved",
            "Now make the job use more than 16 GiB of memory in total, anonymous and cache together, and survive because the cache gave way.",
            fig("res-tree"),
            "saved=1",
            "Any anonymous size up to 15 GiB (at 100%; with the batch step, 15.25 of the 16), with enough cache that the two together pass 16 GiB: 10 GiB of anonymous memory and 8 of cache, for example. The kernel drops clean cache pages to stay at the limit, `memory.events` counts the `max` hits, and no one is killed.
\nTwo things follow for reading Slurm's numbers. `memory.peak` and `MaxRSS` (which counts the cache) sit at the limit, though the program's own memory is far below it: a full cgroup is not a job in danger. And the job that is killed is the one whose anonymous memory, its arrays and frames, does not fit: no setting for the cache will save it.",
        )
        .hint("Keep the anonymous memory under the limit, then read more data.")
        .text(
            r##"
**Run on the machine this was written on** (Ubuntu on ARM, cgroup v2, no root): systemd can make the same kind of group for one command. `grow.py` appends 10 MiB `bytearray`s and prints the group's `memory.current` after each:

```
$ systemd-run --user --scope -p MemoryMax=50M -p OOMPolicy=continue sh inside.sh
0::/user.slice/user-1002.slice/user@1002.service/app.slice/run-p1147024-i1146717.scope
memory.max: 52428800
10 MiB allocated, memory.current = 16244736
20 MiB allocated, memory.current = 26730496
30 MiB allocated, memory.current = 37216256
40 MiB allocated, memory.current = 47702016
Killed
exit status: 137
low 0
high 0
max 53
oom 1
oom_kill 1
oom_group_kill 0
sock_throttled 0
memory.peak: 52428800
```

The script `inside.sh` read `/proc/self/cgroup` for the group's path, ran `grow.py`, and then `memory.events` and `memory.peak`. `max 53` counts the times the group reached its limit and the kernel reclaimed; `oom 1` and `oom_kill 1` the one time reclaim could not help. The OOM killer chose the largest process, Python, and the shell survived to read the files. Without `-p OOMPolicy=continue` systemd stopped the whole scope after the kill (`Terminated`, status 143): a policy of systemd's, which Slurm's `--oom-kill-step` resembles. Reading a 120 MiB file in the same 50 MiB group ended with status 0 and `oom_kill 0`, the cache reclaimed; writing one with `dd` to the ext4 disk was killed every time, in 8 runs of 8: at the kill, `memory.stat` showed `file_dirty 0` and between 36 and 44 MB as `file_writeback`, cache on its way to disk, which reclaim could not drop until the writes finished. Clean cache gives way at once; cache being written does not, and in a group of 50 MiB the disk did not keep up. (A file on a tmpfs such as `/tmp` is never dropped at all without swap: it is memory, not cache.)

Cores: `taskset -c 1 grep Cpus_allowed_list /proc/self/status` printed `Cpus_allowed_list:	1`. A cpuset is a fence of the same kind: the program sees and uses only those cores. `-p AllowedCPUs=1` did nothing here, since the user's systemd was not given the cpuset controller (the scope's `cgroup.controllers` read `memory pids`); slurmstepd runs as root and has it. macOS has no cgroups; try this on your Linux server.
"##,
        )
        .multi(
            "fences",
            "A site has `TaskPlugin=task/cgroup,task/affinity` and turns on `ConstrainCores`, `ConstrainRAMSpace` and `ConstrainDevices`. `ConstrainSwapSpace` stays off, and the nodes have no swap, as compute nodes usually do not. Your job has 4 cores, `--mem=16G` and one GPU of a node's eight. Tick everything that is true.",
            &[
                "A NumPy step that starts 16 threads is killed for using more than its 4 cores",
                "A NumPy step that starts 16 threads runs, its threads sharing the 4 cores, and takes longer",
                "A step whose arrays pass 16 GiB is killed by the kernel and ends OUT_OF_MEMORY",
                "Reading 40 GB of Parquet with 2 GiB of arrays gets the step killed, since the cache is counted",
                "Opening the device files of the other seven GPUs is refused, so `nvidia-smi` and CUDA can reach only the job's GPU",
                "With `ConstrainRAMSpace=no` (and swap still unconstrained), the same 20 GiB step still ends OUT_OF_MEMORY at 16 GiB",
            ],
            &[1, 2, 4],
            "Three are true. Cores are a cpuset: nothing is killed for starting too many threads; 16 threads take turns on 4 cores, and each runs a quarter of the time. (A thread pool sized from the node's core count is the usual cause; set `OMP_NUM_THREADS` from `SLURM_CPUS_PER_TASK`.) Memory is the hard fence: when anonymous memory passes `memory.max`, the kernel kills a process of the step (usually the largest), inside the job's cgroup only, and the step is marked OUT_OF_MEMORY. Devices: the eBPF program allows only the GPU in the job's GRES, so the others cannot be opened.
\nThe cache does not kill: it is reclaimed, as the figure showed, though it will push `MaxRSS` up. And with `ConstrainRAMSpace=no` (the default) and `ConstrainSwapSpace` off, there is no `memory.max` from Slurm at all (with `ConstrainSwapSpace=yes`, as in the example above, the swap limit would be written there instead): the step grows past its request into memory other jobs were promised, until the node itself runs short.",
        )
        .hint("Which of the three fences kills, and which only slows or hides?")
        .text(
            r##"
**Memory is what users get wrong most.** Ask too little and the job dies; ask too much and it waits longer, strands cores, and on LUMI's `small` pays for memory slices it never touched. The way to know is to measure a finished job (**not run**):

```
sacct -j 4300_17 -o JobID,AllocCPUS,Elapsed,TotalCPU,ReqMem,MaxRSS,State
```

From the 26.11 `sacct` page: `TotalCPU` is "The sum of the SystemCPU and UserCPU time used", `MaxRSS` the "Maximum resident set size of all tasks in job", and `ReqMem` "Minimum required memory for the job", "only from the job allocation, not the step". `seff 4300_17`, a script in Slurm's `contribs` that a site may install, prints two lines, worked out as its source does:

- `CPU Efficiency`: `TotalCPU` ÷ (`Elapsed` × CPUs) × 100, "of" the core-walltime;
- `Memory Efficiency`: the step's memory, the sum of its tasks' peaks (`TRESUsageInTot`; for one task, its `MaxRSS`), ÷ the memory allocated (`AllocTRES`) × 100, taking the step with the most.

`--exclusive` does not change the memory arithmetic: the `sbatch` page says such a job "is allocated all CPUs and GRES on all nodes in the allocation, but is only allocated as much memory as it requested". With `ConstrainRAMSpace=yes`, a job holding a whole c1 node with `--exclusive --mem=16G` is still killed at 16 GiB, with 240 GiB idle beside it; `--mem=0` asks for all of it.
"##,
        )
        .about(
            "eff",
            "One task of the nightly array ran 20 minutes on 4 CPUs; `sacct` shows `TotalCPU` 00:52:00, `ReqMem` 16G and `MaxRSS` 5.6G. What CPU efficiency does `seff` report, in per cent?",
            cpu_eff,
            0.5,
            "%",
            &format!(
                "{cpu_eff:.0}%. The core-walltime is 20 minutes × 4 CPUs = 80 core-minutes, and the task used 52: 52 ÷ 80 = {cpu_eff:.0}%. Its memory efficiency is 5.6 ÷ 16 = {mem_eff:.0}%.
\nRead both before changing anything. The missing 35% of the CPU is time the task's cores were allocated and not computing, waiting for files or running on one thread; more cores would not shorten that part. 35% of the memory is the request: `--mem=8G` leaves room above the 5.6 GiB peak, lets 32 tasks share a c1 node instead of 16, and on LUMI's `small` halves the bill, as the first lesson computed. Check that the `MaxRSS` is not mostly cache before cutting further: the figure showed how cache fills whatever room there is."
            ),
        )
        .hint("seff divides the CPU time used by the elapsed time times the CPUs.")
        .text(
            r##"
**Sharing one GPU.** A GPU in `--gres=gpu:1` is whole: one job, all its memory, all its compute. For the 24 one-hour sweep trials that may be four times what each needs. Slurm offers two ways to share, each a GRES of its own, and `gres.html` is plain about what they promise:

- **MPS** (`GresTypes=gpu,mps`, `Gres=gpu:2,mps:200`): CUDA's Multi-Process Service, by which "each job is allocated some percentage of the GPU's resources". `--gres=mps:25` gets a job `CUDA_MPS_ACTIVE_THREAD_PERCENTAGE=25`, the share of the GPU's compute its CUDA contexts may use, a limit set from the job's own environment; a prolog the site writes starts the MPS server. Jobs of different users do not share the GPU at once: they "cannot truly run concurrently on the GPU with MPS; rather, the GPU will be time-sliced between the users". A request "must be satisfied using only one GPU per node".
- **Shards** (`Gres=gpu:2,shard:64`): "While it does permit multiple jobs to run on a given GPU, by default it does not fence the processes running on the GPU nor constrain its device memory; it only allows the GPU to be shared." A shard is a count for the scheduler, not a slice of the GPU.

New in 26.11, `ConstrainDeviceMemory=yes` in `cgroup.conf` gives each shard "a proportional slice of the device memory of its GPU", enforced through the kernel's `dmem` cgroup controller (kernel 6.14 or later; this machine's kernel lists `dmem` among its controllers). "Exceeding the limit makes further device memory allocations of the job fail." It needs `TaskPlugin=task/cgroup` with `ConstrainDevices=yes` ("Enabling ConstrainDeviceMemory without them is rejected at startup") and the `dmem` controller delegated to Slurm's cgroup, and a driver that registers dmem regions: "amdgpu and xe since kernel 6.14, NVIDIA since driver release 610". A GPU without one "keeps today's unenforced behavior", and so do coherent platforms, whose GPU memory "is managed as system memory". Memory under CUDA's unified memory is not charged, and MIG instances are not covered.

**MIG** is the third way: some newer NVIDIA GPUs, such as the A100, split by the administrator into "up to seven separate, isolated GPU instances", each a GPU with its own type to Slurm (`AutoDetect=nvml` finds them). "Slurm expects MIG devices to already be partitioned, and does not support dynamic MIG partitioning."
"##,
        )
        .figure(
            fig("res-share"),
            "One GPU with 64 GiB of device memory, and four sweep trials that each want a quarter of it, as a model. Trial 1 starts first and its memory is the slider; trials 2 to 4 start after it and take 12 GiB each, failing with an out-of-memory error if the GPU has no room left. The four settings: a whole GPU each (`--gres=gpu:1`); one of 4 shards each; the same with `ConstrainDeviceMemory=yes` (a slice of 64 ÷ 4 = 16 GiB a shard); `--gres=mps:25` each, of `mps:100` on the GPU.",
        )
        .goal(
            "crash",
            "Find a setting, and a memory size for trial 1, in which trial 1's memory makes another trial fail.",
            fig("res-share"),
            "victim=1",
            "Shards without `ConstrainDeviceMemory`, or MPS, with trial 1 above 28 GiB: at 32 GiB, 32 + 12 + 12 = 56 leaves 8 GiB, and trial 4's 12 do not fit. Its error comes from CUDA in trial 4's own log, and its own `sacct` line ends in `FAILED`: nothing in Slurm points at trial 1. Under both settings all four were promised a quarter. MPS limits each trial's compute, shards limit nothing, and Slurm puts no limit on memory under either (MPS can, through `CUDA_MPS_PINNED_DEVICE_MEM_LIMIT`, if the site's prolog sets it).
\nWith `ConstrainDeviceMemory=yes` the same growth stops at trial 1's own 16 GiB slice: its allocation fails, the others run. With whole GPUs nothing is shared, and three trials wait in the queue instead. That is the trade: sharing packs more trials onto the GPUs only if every trial keeps to its share, or if the site has turned on the fence.",
        )
        .hint("Which settings promise a quarter of the GPU without enforcing its memory? Then grow trial 1 past what the other three leave.")
        .text(
            "**What you can do now**

- Say what `cons_tres` with `CR_Core_Memory` allocates on a node, and count the jobs a node holds by cores, by memory and by GPUs.
- Find the cores that memory strands, and the request that frees them.
- Turn `--cpus-per-task` and `--mem-per-cpu` into the cores, threads and memory a job gets on a hyper-threaded node.
- Place tasks beside their GPUs with `--distribution`, `--cpu-bind` and `--gpu-bind`, and read `gres.conf`'s `Cores=`.
- Read the cgroup files Slurm writes, compute `memory.max` for a request, and tell a kill for memory from a slowdown for cores.
- Compute `seff`'s efficiencies from `sacct`, and size the next request from them.
- Say what whole GPUs, MPS, shards and shards with `ConstrainDeviceMemory` promise and enforce.

Next: the machinery that does all this, Slurm's daemons and the state they keep.",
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
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// GiB as bytes.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn gib(value: f64) -> u64 {
    (value * 1_073_741_824.0).round() as u64
}

/// A size in GiB with at most two decimals ("16", "0.25", "16.8").
fn size(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

// Packing jobs onto two nodes.

/// A node of the packing figure.
#[derive(Clone, Copy, Debug)]
struct NodeShape {
    name: &'static str,
    cores: u32,
    /// GiB.
    mem: u32,
    gpus: u32,
}

const PNODES: [NodeShape; 2] = [
    NodeShape {
        name: "c1",
        cores: 128,
        mem: 256,
        gpus: 0,
    },
    NodeShape {
        name: "g1",
        cores: 56,
        mem: 480,
        gpus: 8,
    },
];

/// A kind of job in the queue.
#[derive(Clone, Copy, Debug)]
struct Kind {
    name: &'static str,
    cores: u32,
    /// GiB.
    mem: u32,
    gpus: u32,
    count: u32,
}

const KINDS: [Kind; 5] = [
    Kind {
        name: "fine-tune",
        cores: 28,
        mem: 240,
        gpus: 4,
        count: 1,
    },
    Kind {
        name: "sweep trial",
        cores: 7,
        mem: 90,
        gpus: 1,
        count: 24,
    },
    Kind {
        name: "features task",
        cores: 4,
        mem: 16,
        gpus: 0,
        count: 365,
    },
    Kind {
        name: "preprocess",
        cores: 16,
        mem: 200,
        gpus: 0,
        count: 1,
    },
    Kind {
        name: "notebook",
        cores: 2,
        mem: 8,
        gpus: 0,
        count: 1,
    },
];

/// A job started on a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    kind: usize,
    node: usize,
    exclusive: bool,
}

/// What a node lacks for a job.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Short {
    /// The node is held whole by an exclusive job, or an exclusive job
    /// asks for a node that is not empty.
    held: bool,
    no_gpus: bool,
    cores: bool,
    mem: bool,
    gpus: bool,
}

impl Short {
    fn fits(self) -> bool {
        self == Self::default()
    }

    /// Short of memory and of nothing else.
    fn only_mem(self) -> bool {
        self == Self {
            mem: true,
            ..Self::default()
        }
    }
}

/// Jobs packed onto two nodes by cons_tres's rules.
#[derive(Clone, Debug)]
pub struct Pack {
    left: [u32; 5],
    runs: Vec<Run>,
    selected: Option<usize>,
    exclusive: bool,
    said: String,
}

impl Pack {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            left: KINDS.map(|k| k.count),
            runs: Vec::new(),
            selected: None,
            exclusive: false,
            said: "Press a job in the queue, then a node.".to_owned(),
        }
    }

    /// Cores, GiB and GPUs in use on `node`.
    fn used(&self, node: usize) -> (u32, u32, u32) {
        let shape = PNODES[node];
        self.runs
            .iter()
            .filter(|r| r.node == node)
            .fold((0, 0, 0), |(c, m, g), r| {
                let k = KINDS[r.kind];
                if r.exclusive {
                    (c + shape.cores, m + k.mem, g + shape.gpus)
                } else {
                    (c + k.cores, m + k.mem, g + k.gpus)
                }
            })
    }

    fn free(&self, node: usize) -> (u32, u32, u32) {
        let shape = PNODES[node];
        let (c, m, g) = self.used(node);
        (
            shape.cores.saturating_sub(c),
            shape.mem.saturating_sub(m),
            shape.gpus.saturating_sub(g),
        )
    }

    fn short(&self, kind: usize, node: usize, exclusive: bool) -> Short {
        let k = KINDS[kind];
        let shape = PNODES[node];
        let (c, m, g) = self.free(node);
        let busy = self.runs.iter().any(|r| r.node == node);
        let held = self.runs.iter().any(|r| r.node == node && r.exclusive);
        Short {
            held: held || (exclusive && busy),
            no_gpus: k.gpus > 0 && shape.gpus == 0,
            cores: k.cores > c,
            mem: k.mem > m,
            gpus: shape.gpus > 0 && k.gpus > g,
        }
    }

    /// Why `kind` cannot start on `node`, in words.
    fn why(&self, kind: usize, node: usize, exclusive: bool) -> String {
        let k = KINDS[kind];
        let s = self.short(kind, node, exclusive);
        let (c, m, g) = self.free(node);
        let name = PNODES[node].name;
        let mut parts = Vec::new();
        if s.held {
            parts.push(if exclusive {
                format!("--exclusive needs {name} empty")
            } else {
                format!("{name} is held whole by an --exclusive job")
            });
        }
        if s.no_gpus {
            parts.push(format!("{name} has no GPUs"));
        }
        if s.cores && !s.held {
            parts.push(format!("needs {} cores, {c} free", k.cores));
        }
        if s.mem {
            parts.push(format!("needs {} GiB, {m} free", k.mem));
        }
        if s.gpus && !s.held {
            parts.push(format!("needs {} GPUs, {g} free", k.gpus));
        }
        parts.join("; ")
    }

    /// The first waiting kind that fits no node while a node it could
    /// use lacks only memory and has at least half its cores idle.
    fn stranded(&self) -> Option<(usize, usize)> {
        (0..KINDS.len())
            .filter(|&k| self.left[k] > 0)
            .filter(|&k| (0..PNODES.len()).all(|n| !self.short(k, n, false).fits()))
            .find_map(|k| {
                (0..PNODES.len())
                    .find(|&n| {
                        self.short(k, n, false).only_mem() && self.free(n).0 * 2 >= PNODES[n].cores
                    })
                    .map(|n| (k, n))
            })
    }

    fn start(&mut self, node: usize) {
        let Some(kind) = self.selected else {
            self.said = "Press a job in the queue first.".to_owned();
            return;
        };
        let k = KINDS[kind];
        let name = PNODES[node].name;
        if self.left[kind] == 0 {
            self.said = format!("No {} is left in the queue.", k.name);
        } else if self.short(kind, node, self.exclusive).fits() {
            self.runs.push(Run {
                kind,
                node,
                exclusive: self.exclusive,
            });
            self.left[kind] -= 1;
            self.said = format!(
                "Started a {} on {name}{}.",
                k.name,
                if self.exclusive {
                    ", holding the whole node"
                } else {
                    ""
                }
            );
        } else {
            self.said = format!("Not on {name}: {}.", self.why(kind, node, self.exclusive));
        }
    }

    /// The node's jobs as lines: "4 × sweep trial".
    fn listed(&self, node: usize) -> Vec<String> {
        let mut lines = Vec::new();
        for (i, k) in KINDS.iter().enumerate() {
            for exclusive in [false, true] {
                let n = self
                    .runs
                    .iter()
                    .filter(|r| r.node == node && r.kind == i && r.exclusive == exclusive)
                    .count();
                if n > 0 {
                    lines.push(format!(
                        "{n} \u{d7} {}{}",
                        k.name,
                        if exclusive { " (--exclusive)" } else { "" }
                    ));
                }
            }
        }
        lines
    }

    fn ask(k: Kind) -> String {
        if k.gpus == 0 {
            format!("{} cores, {} GiB", k.cores, k.mem)
        } else {
            format!(
                "{} cores, {} GiB, {}",
                k.cores,
                k.mem,
                if k.gpus == 1 {
                    "1 GPU".to_owned()
                } else {
                    format!("{} GPUs", k.gpus)
                }
            )
        }
    }
}

impl Figure for Pack {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (6.0, 13.0),
            "lf-small lf-muted",
            "Queue: press a job, then the node to start it on",
        );
        for (i, k) in KINDS.iter().enumerate() {
            let y = 20.0 + 19.0 * i as f64;
            let chosen = self.selected == Some(i);
            svg.hit(&format!("job:{i}"), &format!("Select {}", k.name), |s| {
                s.rect(
                    (4.0, y, 392.0, 17.0),
                    3.0,
                    if chosen { "lf-bit lf-chosen" } else { "lf-bit" },
                );
                s.text((10.0, y + 12.5), "lf-small lf-bold", k.name);
                s.text((118.0, y + 12.5), "lf-small", &Self::ask(*k));
                s.text(
                    (390.0, y + 12.5),
                    "lf-end lf-small lf-muted",
                    &if self.left[i] == 0 {
                        "none left".to_owned()
                    } else {
                        format!("{} left", self.left[i])
                    },
                );
            });
        }
        let stranded = self.stranded();
        for (n, shape) in PNODES.iter().enumerate() {
            let x = 4.0 + 198.0 * n as f64;
            let y = 120.0;
            let fits = self
                .selected
                .is_some_and(|k| self.short(k, n, self.exclusive).fits());
            let (uc, um, ug) = self.used(n);
            let label = format!("Start the selected job on {}", shape.name);
            svg.hit(&format!("node:{n}"), &label, |s| {
                s.rect(
                    (x, y, 194.0, 172.0),
                    4.0,
                    if fits { "lf-bit lf-chosen" } else { "lf-bit" },
                );
                s.text((x + 8.0, y + 16.0), "lf-bold", shape.name);
                s.text(
                    (x + 186.0, y + 16.0),
                    "lf-end lf-small lf-muted",
                    &if shape.gpus == 0 {
                        format!("{} cores, {} GiB", shape.cores, shape.mem)
                    } else {
                        format!(
                            "{} cores, {} GiB, {} GPUs",
                            shape.cores, shape.mem, shape.gpus
                        )
                    },
                );
                let bars = [
                    ("cores", uc, shape.cores, "lf-c1"),
                    ("GiB", um, shape.mem, "lf-c2"),
                ];
                for (b, (what, used, total, class)) in bars.into_iter().enumerate() {
                    let by = y + 26.0 + 30.0 * b as f64;
                    let strand = stranded.is_some_and(|(_, sn)| sn == n) && what == "cores";
                    s.text(
                        (x + 8.0, by + 10.0),
                        "lf-small",
                        &format!(
                            "{used}/{total} {what}{}",
                            if strand { ", stranded" } else { "" }
                        ),
                    );
                    s.rect((x + 8.0, by + 14.0, 178.0, 8.0), 2.0, "lf-box");
                    if used > 0 {
                        let share = (f64::from(used) / f64::from(total)).min(1.0);
                        s.rect((x + 8.0, by + 14.0, 178.0 * share, 8.0), 2.0, class);
                    }
                }
                let gy = y + 86.0;
                if shape.gpus == 0 {
                    s.text((x + 8.0, gy + 10.0), "lf-small lf-muted", "no GPUs");
                } else {
                    s.text(
                        (x + 8.0, gy + 10.0),
                        "lf-small",
                        &format!("{ug}/{} GPUs", shape.gpus),
                    );
                    for g in 0..shape.gpus {
                        let class = if g < ug { "lf-c3" } else { "lf-box" };
                        s.rect(
                            (x + 8.0 + 22.5 * f64::from(g), gy + 14.0, 19.0, 8.0),
                            1.5,
                            class,
                        );
                    }
                }
                let lines = self.listed(n);
                if lines.is_empty() {
                    s.text((x + 8.0, y + 130.0), "lf-small lf-muted", "idle");
                }
                let shown = if lines.len() > 3 { 2 } else { lines.len() };
                for (i, line) in lines.iter().take(shown).enumerate() {
                    s.text((x + 8.0, y + 130.0 + 14.0 * i as f64), "lf-small", line);
                }
                if lines.len() > 3 {
                    s.text(
                        (x + 8.0, y + 158.0),
                        "lf-small lf-muted",
                        &format!("and {} more kinds", lines.len() - 2),
                    );
                }
            });
        }
        let (class, second) = match stranded {
            Some((k, n)) => (
                "lf-small lf-warn",
                format!(
                    "The {} waits: {} lacks only memory, with {} cores idle.",
                    KINDS[k].name,
                    PNODES[n].name,
                    self.free(n).0
                ),
            ),
            None => ("lf-small lf-muted", String::new()),
        };
        svg.text((6.0, 312.0), "lf-small", &self.said);
        svg.text((6.0, 330.0), class, &second);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("exclusive", "--exclusive", self.exclusive),
            button("undo", "End the last job", !self.runs.is_empty()),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("job:").and_then(|i| i.parse::<usize>().ok())
            && i < KINDS.len()
        {
            self.selected = Some(i);
            self.said = format!("Selected the {}: now press a node.", KINDS[i].name);
        }
        if let Some(n) = action.hit("node:").and_then(|n| n.parse::<usize>().ok())
            && n < PNODES.len()
        {
            self.start(n);
        }
        match action.pressed() {
            Some("exclusive") => self.exclusive = !self.exclusive,
            Some("undo") => {
                if let Some(r) = self.runs.pop() {
                    self.left[r.kind] += 1;
                    self.said =
                        format!("Ended a {} on {}.", KINDS[r.kind].name, PNODES[r.node].name);
                }
            }
            Some("reset") => *self = Self::new(&fig("res-pack")),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let nodes: Vec<String> = (0..PNODES.len())
            .map(|n| {
                let (c, m, g) = self.free(n);
                let shape = PNODES[n];
                if shape.gpus == 0 {
                    format!(
                        "{} has {c} of {} cores and {m} of {} GiB free",
                        shape.name, shape.cores, shape.mem
                    )
                } else {
                    format!(
                        "{} has {c} of {} cores, {m} of {} GiB and {g} of {} GPUs free",
                        shape.name, shape.cores, shape.mem, shape.gpus
                    )
                }
            })
            .collect();
        let end = match (self.stranded(), self.selected) {
            (Some((k, n)), _) => format!(
                "; the {} cannot start anywhere, although {} has {} idle cores, because {}",
                KINDS[k].name,
                PNODES[n].name,
                self.free(n).0,
                self.why(k, n, false)
            ),
            (None, Some(k)) => {
                let fits: Vec<&str> = (0..PNODES.len())
                    .filter(|&n| self.short(k, n, self.exclusive).fits())
                    .map(|n| PNODES[n].name)
                    .collect();
                if fits.is_empty() {
                    format!("; the selected {} fits on no node now", KINDS[k].name)
                } else {
                    format!(
                        "; the selected {} fits on {}",
                        KINDS[k].name,
                        fits.join(" and ")
                    )
                }
            }
            (None, None) => String::new(),
        };
        format!("{}{end}.", nodes.join(", and "))
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "stranded" => flag(want, self.stranded().is_some()),
            "running" => is(want, self.runs.len() as f64),
            _ => false,
        })
    }
}

// Tasks placed on the sockets of a node.

const TASK_CHOICES: [usize; 3] = [2, 4, 8];
/// CPUs each task gets.
const CPT: usize = 2;
/// Cores a socket has.
const PER_SOCKET: usize = 8;

/// A job's tasks placed under `--distribution`, `--cpu-bind` and
/// `--gpu-bind`.
#[derive(Clone, Debug)]
pub struct Bind {
    tasks: usize,
    cyclic: bool,
    bound: bool,
    closest: bool,
}

impl Bind {
    /// Starts at 4 tasks, `block:block`, bound to cores, no GPU binding.
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            tasks: 1,
            cyclic: false,
            bound: true,
            closest: false,
        }
    }

    fn ntasks(&self) -> usize {
        TASK_CHOICES[self.tasks]
    }

    /// The first core of task `t`.
    fn first_core(&self, t: usize) -> usize {
        if self.cyclic {
            let socket = t % 2;
            let slot = t / 2;
            PER_SOCKET * socket + CPT * slot
        } else {
            CPT * t
        }
    }

    fn socket(&self, t: usize) -> usize {
        self.first_core(t) / PER_SOCKET
    }

    /// The GPU task `t` uses.
    fn gpu(&self, t: usize) -> usize {
        if self.bound && self.closest {
            self.socket(t)
        } else {
            t % 2
        }
    }

    fn beside(&self, t: usize) -> bool {
        self.bound && self.gpu(t) == self.socket(t)
    }

    fn far(&self) -> usize {
        (0..self.ntasks()).filter(|&t| !self.beside(t)).count()
    }

    fn idle_gpus(&self) -> usize {
        (0..2)
            .filter(|&g| (0..self.ntasks()).all(|t| self.gpu(t) != g))
            .count()
    }

    fn users(&self, g: usize) -> Vec<String> {
        (0..self.ntasks())
            .filter(|&t| self.gpu(t) == g)
            .map(|t| format!("t{t}"))
            .collect()
    }

    fn command(&self) -> (String, String) {
        (
            format!(
                "srun -n{} -c{CPT} --distribution=block:{}",
                self.ntasks(),
                if self.cyclic { "cyclic" } else { "block" }
            ),
            format!(
                "  --cpu-bind={}{} python train.py",
                if self.bound { "cores" } else { "none" },
                if self.closest {
                    " --gpu-bind=closest"
                } else {
                    ""
                }
            ),
        )
    }
}

impl Figure for Bind {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let n = self.ntasks();
        // Which task owns each core.
        let mut owner = [None; 16];
        if self.bound {
            for t in 0..n {
                let first = self.first_core(t);
                for slot in owner.iter_mut().skip(first).take(CPT) {
                    *slot = Some(t);
                }
            }
        }
        for s in 0..2 {
            let x = 4.0 + 198.0 * s as f64;
            let y = 6.0;
            svg.rect((x, y, 194.0, 72.0), 4.0, "lf-box");
            svg.text(
                (x + 8.0, y + 16.0),
                "lf-small lf-bold",
                &format!("socket {s}, NUMA node {s}"),
            );
            for k in 0..PER_SOCKET {
                let core = PER_SOCKET * s + k;
                let cx = x + 8.0 + 22.5 * k as f64;
                let cy = y + 24.0;
                let class = match owner[core] {
                    Some(t) if self.beside(t) => "lf-c1",
                    Some(_) => "lf-fill-bad",
                    None => "lf-soft",
                };
                svg.rect((cx, cy, 20.0, 40.0), 2.0, class);
                svg.text(
                    (cx + 10.0, cy + 13.0),
                    "lf-mid lf-small lf-muted",
                    &core.to_string(),
                );
                if let Some(t) = owner[core]
                    && core == self.first_core(t)
                {
                    svg.text(
                        (cx + 21.0, cy + 32.0),
                        "lf-mid lf-small lf-bold",
                        &format!("t{t}"),
                    );
                }
            }
        }
        if !self.bound {
            let names: Vec<String> = (0..n).map(|t| format!("t{t}")).collect();
            svg.text(
                (6.0, 98.0),
                "lf-small lf-warn",
                &format!(
                    "unbound: {} may run on any of the 16 cores",
                    names.join(" ")
                ),
            );
        }
        // Lines from each bound task to its GPU.
        let gpu_y = 160.0;
        let gpu_x = |g: usize| 4.0 + 198.0 * g as f64 + 22.0;
        if self.bound {
            for t in 0..n {
                let first = self.first_core(t);
                let s = first / PER_SOCKET;
                let k = first % PER_SOCKET;
                let cx = 4.0 + 198.0 * s as f64 + 8.0 + 22.5 * k as f64 + 21.0;
                let g = self.gpu(t);
                let gx = gpu_x(g) + 30.0 + 90.0 * (t as f64 / n as f64);
                let class = if self.beside(t) {
                    "lf-line lf-thin"
                } else {
                    "lf-bad-line"
                };
                svg.line((cx, 70.0), (gx, gpu_y), class);
            }
        }
        for g in 0..2 {
            let x = gpu_x(g);
            let users = self.users(g);
            svg.rect(
                (x, gpu_y, 150.0, 40.0),
                4.0,
                if users.is_empty() {
                    "lf-box"
                } else {
                    "lf-box lf-chosen"
                },
            );
            svg.text(
                (x + 8.0, gpu_y + 15.0),
                "lf-small lf-bold",
                &format!("GPU {g}, Cores={}-{}", 8 * g, 8 * g + 7),
            );
            svg.text(
                (x + 8.0, gpu_y + 31.0),
                if users.is_empty() {
                    "lf-small lf-warn"
                } else {
                    "lf-small"
                },
                &if users.is_empty() {
                    "idle".to_owned()
                } else {
                    format!("used by {}", users.join(", "))
                },
            );
        }
        let (one, two) = self.command();
        svg.text((6.0, 228.0), "lf-small lf-mono", &one);
        svg.text((6.0, 244.0), "lf-small lf-mono", &two);
        let far = self.far();
        let (class, line) = if far == 0 && self.idle_gpus() == 0 {
            (
                "lf-small lf-good",
                "Every task is bound beside the GPU it uses.".to_owned(),
            )
        } else if !self.bound {
            (
                "lf-small lf-warn",
                "No task is bound: none is promised a place near its GPU.".to_owned(),
            )
        } else if far > 0 {
            (
                "lf-small lf-bad",
                format!("{far} of {n} tasks use the GPU on the other socket."),
            )
        } else {
            (
                "lf-small lf-warn",
                "Every task is beside its GPU, but one GPU is idle.".to_owned(),
            )
        };
        svg.text((6.0, 270.0), class, &line);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("tasks", "Tasks", &["2", "4", "8"], self.tasks),
            pick(
                "dist",
                "Across sockets",
                &["block", "cyclic"],
                usize::from(self.cyclic),
            ),
            pick(
                "cpubind",
                "--cpu-bind",
                &["none", "cores"],
                usize::from(self.bound),
            ),
            pick(
                "gpubind",
                "--gpu-bind",
                &["none", "closest"],
                usize::from(self.closest),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("tasks") {
            self.tasks = o.min(TASK_CHOICES.len() - 1);
        }
        if let Some(o) = action.picked("dist") {
            self.cyclic = o == 1;
        }
        if let Some(o) = action.picked("cpubind") {
            self.bound = o == 1;
        }
        if let Some(o) = action.picked("gpubind") {
            self.closest = o == 1;
        }
    }

    fn readout(&self) -> String {
        let n = self.ntasks();
        let (one, two) = self.command();
        let state = if !self.bound {
            format!(
                "none of the {n} tasks is bound, so the kernel may run any of them on either socket"
            )
        } else {
            let far = self.far();
            let idle = self.idle_gpus();
            format!(
                "{} of {n} tasks are beside the GPU they use and {far} use the GPU on the other socket, with {}",
                n - far,
                if idle == 0 {
                    "both GPUs in use".to_owned()
                } else {
                    format!("{idle} GPU idle")
                }
            )
        };
        format!("With {one} {}, {state}.", two.trim())
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "tasks" => is(want, self.ntasks() as f64),
            "beside" => flag(want, self.bound && self.far() == 0),
            "idle" => is(want, self.idle_gpus() as f64),
            "far" => is(want, self.far() as f64),
            "bound" => flag(want, self.bound),
            _ => false,
        })
    }
}

// The cgroup tree of a node with two jobs.

/// Job 4242's request, MiB.
const A_MIB: u64 = 16 * 1024;
/// Job 4243's request, MiB.
const B_MIB: u64 = 32 * 1024;
/// Job 4242's batch step, GiB.
const BATCH: f64 = 0.25;
/// Job 4243's step 0, GiB.
const B_ANON: f64 = 20.0;

/// What the kernel did to job 4242.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Outcome {
    /// `memory.max` in bytes; `None` for "max".
    max: Option<u64>,
    current: u64,
    peak: u64,
    /// Cache kept, GiB.
    kept: f64,
    reclaimed: bool,
    killed: bool,
}

/// A node's cgroup tree with two jobs and their steps.
#[derive(Clone, Debug)]
pub struct Tree {
    /// Step 0's anonymous memory, GiB.
    anon: u32,
    /// Step 0's page cache, GiB.
    cache: u32,
    constrain: bool,
    /// `AllowedRAMSpace`, per cent.
    allowed: u32,
}

impl Tree {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            anon: 6,
            cache: 4,
            constrain: true,
            allowed: 100,
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn limit(&self) -> u64 {
        limit_bytes(A_MIB, self.allowed as f32, TREE_REAL_MIB)
    }

    #[allow(clippy::cast_precision_loss)]
    fn outcome(&self) -> Outcome {
        let need = BATCH + f64::from(self.anon);
        let cache = f64::from(self.cache);
        if !self.constrain {
            let current = gib(need + cache);
            return Outcome {
                max: None,
                current,
                peak: current,
                kept: cache,
                reclaimed: false,
                killed: false,
            };
        }
        let limit = self.limit();
        if gib(need) > limit {
            return Outcome {
                max: Some(limit),
                current: gib(BATCH),
                peak: limit,
                kept: 0.0,
                reclaimed: false,
                killed: true,
            };
        }
        let room = (limit - gib(need)) as f64 / 1_073_741_824.0;
        let kept = cache.min(room);
        let reclaimed = kept < cache;
        let current = gib(need) + gib(kept);
        Outcome {
            max: Some(limit),
            current: current.min(limit),
            peak: if reclaimed { limit } else { current },
            kept,
            reclaimed,
            killed: false,
        }
    }

    fn over_request(&self) -> bool {
        BATCH + f64::from(self.anon + self.cache) > 16.0
    }
}

impl Figure for Tree {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let o = self.outcome();
        svg.text(
            (6.0, 13.0),
            "lf-small lf-mono lf-muted",
            "/sys/fs/cgroup/system.slice/slurmstepd.scope/",
        );
        // Job 4242.
        let y = 20.0;
        svg.rect((4.0, y, 392.0, 172.0), 4.0, "lf-box");
        svg.text(
            (12.0, y + 16.0),
            "lf-small lf-bold",
            "job_4242: features task, --mem=16G",
        );
        svg.text(
            (388.0, y + 16.0),
            if o.killed {
                "lf-end lf-small lf-bad"
            } else {
                "lf-end lf-small lf-good"
            },
            if o.killed {
                "python OOM-killed"
            } else {
                "running"
            },
        );
        let max = o.max.map_or("max".to_owned(), |m| m.to_string());
        let events = format!(
            "memory.events: max {}, oom {}, oom_kill {}",
            if o.reclaimed || o.killed { ">0" } else { "0" },
            u8::from(o.killed),
            u8::from(o.killed)
        );
        let files = [
            format!("memory.max      {max}"),
            format!("memory.current  {}", o.current),
            format!("memory.peak     {}", o.peak),
            events,
            "cpuset.cpus.effective  0-3".to_owned(),
        ];
        for (i, line) in files.iter().enumerate() {
            let class = if i == 3 && o.killed {
                "lf-small lf-mono lf-bad"
            } else if i == 0 && o.max.is_none() {
                "lf-small lf-mono lf-warn"
            } else {
                "lf-small lf-mono"
            };
            svg.text((12.0, y + 32.0 + 13.0 * i as f64), class, line);
        }
        // The bar: anonymous and cache against the limit, on 0 to 48 GiB.
        let scale = 376.0 / 48.0;
        let by = y + 98.0;
        svg.rect((12.0, by, 376.0, 10.0), 2.0, "lf-box");
        let anon = if o.killed {
            BATCH
        } else {
            BATCH + f64::from(self.anon)
        };
        svg.rect((12.0, by, anon * scale, 10.0), 2.0, "lf-c1");
        if o.kept > 0.0 {
            svg.rect(
                (12.0 + anon * scale, by, o.kept * scale, 10.0),
                2.0,
                "lf-c2",
            );
        }
        if let Some(m) = o.max {
            #[allow(clippy::cast_precision_loss)]
            let lx = 12.0 + m as f64 / 1_073_741_824.0 * scale;
            svg.line((lx, by - 4.0), (lx, by + 14.0), "lf-accent-line");
        }
        svg.text(
            (12.0, by + 24.0),
            "lf-small lf-muted",
            &format!(
                "anonymous {} GiB, cache {} GiB of {}; line: memory.max",
                size(anon),
                size(o.kept),
                size(f64::from(self.cache))
            ),
        );
        // Its steps.
        let sy = y + 128.0;
        svg.rect((12.0, sy, 150.0, 38.0), 3.0, "lf-soft");
        svg.text((18.0, sy + 15.0), "lf-small lf-bold", "step_batch: bash");
        svg.text((18.0, sy + 30.0), "lf-small", "anonymous 0.25 GiB");
        svg.rect(
            (170.0, sy, 218.0, 38.0),
            3.0,
            if o.killed { "lf-fill-bad" } else { "lf-soft" },
        );
        svg.text(
            (176.0, sy + 15.0),
            "lf-small lf-bold",
            "step_0/user/task_0: python",
        );
        svg.text(
            (176.0, sy + 30.0),
            "lf-small",
            &if o.killed {
                "killed; step marked OUT_OF_MEMORY".to_owned()
            } else {
                format!("anonymous {} GiB, running", self.anon)
            },
        );
        // Job 4243.
        let y2 = 200.0;
        svg.rect((4.0, y2, 392.0, 96.0), 4.0, "lf-box");
        svg.text(
            (12.0, y2 + 16.0),
            "lf-small lf-bold",
            "job_4243: evaluation, --mem=32G",
        );
        svg.text((388.0, y2 + 16.0), "lf-end lf-small lf-good", "running");
        let bmax = limit_bytes(B_MIB, 100.0, TREE_REAL_MIB);
        let lines = [
            format!(
                "memory.max      {}",
                if self.constrain {
                    bmax.to_string()
                } else {
                    "max".to_owned()
                }
            ),
            format!("memory.current  {}", gib(B_ANON)),
            "memory.events: max 0, oom 0, oom_kill 0".to_owned(),
            "cpuset.cpus.effective  4-11".to_owned(),
        ];
        for (i, line) in lines.iter().enumerate() {
            svg.text(
                (12.0, y2 + 32.0 + 13.0 * i as f64),
                "lf-small lf-mono",
                line,
            );
        }
        let note = if o.killed {
            (
                "lf-small lf-bad",
                "Detected 1 oom_kill event in StepId=4242.0.".to_owned(),
            )
        } else if !self.constrain && self.over_request() {
            (
                "lf-small lf-warn",
                format!(
                    "No limit: job 4242 uses {} GiB of the 16 it asked for.",
                    size(BATCH + f64::from(self.anon + self.cache))
                ),
            )
        } else if o.reclaimed {
            (
                "lf-small lf-good",
                "Cache reclaimed at the limit; no one killed.".to_owned(),
            )
        } else {
            ("lf-small lf-muted", "Under the limit.".to_owned())
        };
        svg.text((6.0, 316.0), note.0, &note.1);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "anon",
                "Step 0 anonymous",
                (0.0, 24.0, 1.0),
                f64::from(self.anon),
                format!("{} GiB", self.anon),
            ),
            slider(
                "cache",
                "Step 0 page cache",
                (0.0, 24.0, 1.0),
                f64::from(self.cache),
                format!("{} GiB", self.cache),
            ),
            slider(
                "allowed",
                "AllowedRAMSpace",
                (100.0, 120.0, 5.0),
                f64::from(self.allowed),
                format!("{}%", self.allowed),
            ),
            toggle("constrain", "ConstrainRAMSpace=yes", self.constrain),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("anon") {
            self.anon = stop(v, 0, 24);
        }
        if let Some(v) = action.set("cache") {
            self.cache = stop(v, 0, 24);
        }
        if let Some(v) = action.set("allowed") {
            self.allowed = stop(v / 5.0, 20, 24) * 5;
        }
        if action.pressed() == Some("constrain") {
            self.constrain = !self.constrain;
        }
    }

    fn readout(&self) -> String {
        let o = self.outcome();
        if o.killed {
            format!(
                "Job 4242 needs {} GiB that cannot be reclaimed against a memory.max of {} bytes, so the kernel killed step 0's Python process, its only one (oom_kill 1 in the step and the job), and the step ends OUT_OF_MEMORY, while job 4243 runs on with its 20 GiB.",
                size(BATCH + f64::from(self.anon)),
                o.max.unwrap_or(0)
            )
        } else if o.max.is_none() {
            format!(
                "With ConstrainRAMSpace off, memory.max reads max and job 4242 uses {} GiB, {} its request of 16 GiB, with nothing to stop it.",
                size(BATCH + f64::from(self.anon + self.cache)),
                if self.over_request() {
                    "more than"
                } else {
                    "within"
                }
            )
        } else if o.reclaimed {
            format!(
                "Job 4242 holds {} GiB of anonymous memory and would hold {} GiB of cache, but the kernel kept only {} GiB of cache to stay at its memory.max of {} bytes, and no one was killed.",
                size(BATCH + f64::from(self.anon)),
                self.cache,
                size(o.kept),
                o.max.unwrap_or(0)
            )
        } else {
            format!(
                "Job 4242 uses {} bytes of its memory.max of {} bytes, {} GiB anonymous and {} GiB cache, and both jobs run.",
                o.current,
                o.max.unwrap_or(0),
                size(BATCH + f64::from(self.anon)),
                self.cache
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let o = self.outcome();
        all_wanted(goal, |key, want| match key {
            "killed" => flag(want, o.killed),
            // Job 4243 never shares job 4242's limit.
            "other" => flag(want, true),
            "saved" => flag(
                want,
                self.constrain && o.reclaimed && !o.killed && self.over_request(),
            ),
            "constrain" => flag(want, self.constrain),
            "over" => flag(want, !self.constrain && self.over_request()),
            _ => false,
        })
    }
}

// One GPU shared by four jobs.

/// The GPU's device memory, GiB.
const GPU_MEM: u32 = 64;
/// What each of trials 2 to 4 takes, GiB.
const OTHER: u32 = 12;
/// Shards on the GPU.
const SHARDS: u32 = 4;

const MODELS: [&str; 4] = ["gpu:1", "shard:1", "shard + dmem", "mps:25"];

/// What became of a trial.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Runs(u32),
    Pending,
    /// Out of device memory: another job took it.
    Failed,
    /// Its own slice is full: its allocation past it fails.
    Capped(u32),
}

/// One GPU shared four ways.
#[derive(Clone, Debug)]
pub struct Share {
    model: usize,
    /// Trial 1's device memory, GiB.
    mem: u32,
}

impl Share {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self { model: 1, mem: 12 }
    }

    fn slice() -> u32 {
        GPU_MEM / SHARDS
    }

    fn fates(&self) -> [Fate; 4] {
        match self.model {
            0 => [
                Fate::Runs(self.mem),
                Fate::Pending,
                Fate::Pending,
                Fate::Pending,
            ],
            2 => [
                if self.mem > Self::slice() {
                    Fate::Capped(Self::slice())
                } else {
                    Fate::Runs(self.mem)
                },
                Fate::Runs(OTHER),
                Fate::Runs(OTHER),
                Fate::Runs(OTHER),
            ],
            _ => {
                let mut used = self.mem;
                let mut fates = [Fate::Runs(self.mem); 4];
                for fate in fates.iter_mut().skip(1) {
                    if used + OTHER <= GPU_MEM {
                        used += OTHER;
                        *fate = Fate::Runs(OTHER);
                    } else {
                        *fate = Fate::Failed;
                    }
                }
                fates
            }
        }
    }

    fn victims(&self) -> usize {
        self.fates().iter().filter(|f| **f == Fate::Failed).count()
    }

    fn request(&self) -> &'static str {
        match self.model {
            0 => "--gres=gpu:1",
            1 | 2 => "--gres=shard:1",
            _ => "--gres=mps:25",
        }
    }

    fn compute(&self) -> &'static str {
        match self.model {
            0 => "Compute: all of it, for trial 1 alone.",
            3 => "Compute: 25% each, from CUDA_MPS_ACTIVE_THREAD_PERCENTAGE=25.",
            _ => "Compute: not divided; every trial's kernels share it.",
        }
    }
}

impl Figure for Share {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let fates = self.fates();
        svg.rect((4.0, 6.0, 392.0, 112.0), 4.0, "lf-box");
        svg.text(
            (12.0, 22.0),
            "lf-small lf-bold",
            &format!("GPU 0: {GPU_MEM} GiB of device memory"),
        );
        svg.text(
            (388.0, 22.0),
            "lf-end lf-small lf-muted",
            &format!("each trial: {}", self.request()),
        );
        // Device memory, filled in the order the trials allocate.
        let scale = 376.0 / f64::from(GPU_MEM);
        let by = 34.0;
        svg.rect((12.0, by, 376.0, 26.0), 2.0, "lf-box");
        let mut at = 0.0;
        for (i, fate) in fates.iter().enumerate() {
            let held = match fate {
                Fate::Runs(m) | Fate::Capped(m) => f64::from(*m),
                _ => 0.0,
            };
            if held > 0.0 {
                let class = ["lf-c1", "lf-c2", "lf-c3", "lf-c4"][i];
                svg.rect((12.0 + at * scale, by, held * scale, 26.0), 2.0, class);
                if held * scale >= 22.0 {
                    svg.text(
                        (12.0 + (at + held / 2.0) * scale, by + 17.0),
                        "lf-mid lf-small",
                        &format!("t{}", i + 1),
                    );
                }
                at += held;
            }
        }
        if self.model == 2 {
            for k in 1..SHARDS {
                let x = 12.0 + f64::from(k * Self::slice()) * scale;
                svg.line((x, by - 3.0), (x, by + 29.0), "lf-accent-line lf-dash");
            }
        }
        svg.text(
            (12.0, by + 42.0),
            "lf-small lf-muted",
            &format!(
                "{} GiB of {GPU_MEM} in use{}",
                size(at),
                if self.model == 2 {
                    "; dashed: 16 GiB slices, dmem.max"
                } else {
                    ""
                }
            ),
        );
        svg.text(
            (12.0, by + 62.0),
            if self.model == 3 {
                "lf-small"
            } else {
                "lf-small lf-muted"
            },
            self.compute(),
        );
        svg.text(
            (12.0, by + 78.0),
            "lf-small lf-muted",
            if self.model == 2 {
                "Memory: fenced, 16 GiB a shard."
            } else if self.model == 0 {
                "Memory: all 64 GiB, for trial 1 alone."
            } else {
                "Memory: not fenced by Slurm."
            },
        );
        for (i, fate) in fates.iter().enumerate() {
            let y = 128.0 + 34.0 * i as f64;
            let (class, state) = match fate {
                Fate::Runs(m) => ("lf-small lf-good", format!("running, {m} GiB")),
                Fate::Pending => ("lf-small lf-muted", "PENDING (Resources)".to_owned()),
                Fate::Failed => ("lf-small lf-bad", "CUDA out of memory: FAILED".to_owned()),
                Fate::Capped(m) => (
                    "lf-small lf-warn",
                    format!("allocation past {m} GiB refused"),
                ),
            };
            svg.rect(
                (4.0, y, 392.0, 28.0),
                3.0,
                if *fate == Fate::Failed {
                    "lf-fill-bad"
                } else {
                    "lf-soft"
                },
            );
            let wants = if i == 0 { self.mem } else { OTHER };
            svg.text(
                (12.0, y + 18.0),
                "lf-small lf-bold",
                &format!("trial {}", i + 1),
            );
            svg.text((70.0, y + 18.0), "lf-small", &format!("wants {wants} GiB"));
            svg.text((388.0, y + 18.0), &format!("lf-end {class}"), &state);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("model", "Each trial asks for", &MODELS, self.model),
            slider(
                "mem",
                "Trial 1's memory",
                (4.0, 64.0, 4.0),
                f64::from(self.mem),
                format!("{} GiB", self.mem),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("model") {
            self.model = o.min(MODELS.len() - 1);
        }
        if let Some(v) = action.set("mem") {
            self.mem = stop(v / 4.0, 1, 16) * 4;
        }
    }

    fn readout(&self) -> String {
        let fates = self.fates();
        let state = match self.model {
            0 => "trial 1 has the whole GPU and trials 2 to 4 wait in the queue".to_owned(),
            2 if matches!(fates[0], Fate::Capped(_)) => format!(
                "trial 1 is stopped at its {} GiB slice, its own allocation past it fails, and the other three run",
                Self::slice()
            ),
            _ => {
                let v = self.victims();
                if v == 0 {
                    format!(
                        "all four run in {} GiB of the {GPU_MEM}",
                        self.mem + 3 * OTHER
                    )
                } else {
                    format!(
                        "trial 1's {} GiB leaves too little, and {} of the other trials {} with an out-of-memory error",
                        self.mem,
                        v,
                        if v == 1 { "fails" } else { "fail" }
                    )
                }
            }
        };
        format!(
            "Each trial asks for {} and trial 1 wants {} GiB: {state}.",
            self.request(),
            self.mem
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "victim" => flag(want, self.victims() > 0),
            "model" => want == MODELS[self.model],
            "capped" => flag(want, matches!(self.fates()[0], Fate::Capped(_))),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(per_node(128, 256, 4, 16), 16);
        assert_eq!(128 - per_node(128, 256, 4, 16) * 4, 64);
        assert_eq!(per_node(128, 256, 4, 8), 32);
        assert_eq!(cpus_allocated(3, 2), 4);
        assert_eq!(cpus_allocated(4, 2), 4);
        assert_eq!(cpus_allocated(3, 1), 3);
        // The sbatch page's example: 3 CPUs asked, 4 given, 400M.
        assert_eq!(cpus_allocated(3, 2) * 100, 400);
        assert_eq!(limit_bytes(16 * 1024, 100.0, TREE_REAL_MIB), 17_179_869_184);
        assert_eq!(limit_bytes(16 * 1024, 105.0, TREE_REAL_MIB), 18_038_862_643);
        assert_eq!(limit_bytes(32 * 1024, 100.0, TREE_REAL_MIB), 34_359_738_368);
        // The floor and the ceiling.
        assert_eq!(limit_bytes(10, 100.0, TREE_REAL_MIB), 30 * 1024 * 1024);
        assert_eq!(
            limit_bytes(300 * 1024, 100.0, TREE_REAL_MIB),
            256 * 1024 * 1024 * 1024
        );
        assert!((cpu_efficiency(52.0, 20.0, 4.0) - 65.0).abs() < 1e-9);
        assert!((mem_efficiency(5.6, 16.0) - 35.0).abs() < 1e-9);
        // The systemd run: 50M is 52428800 bytes.
        assert_eq!(50 * 1024 * 1024, 52_428_800);
        assert_eq!(size(0.25), "0.25");
        assert_eq!(size(16.0), "16");
        assert_eq!(gib(1.0), 1_073_741_824);
    }

    #[test]
    fn the_lesson_holds_its_shape() {
        let lesson = resources();
        let n = lesson.steps.len();
        assert!((22..=25).contains(&n), "{n} steps");
        assert_eq!(lesson.questions().count(), 10);
        // Never more than two text steps in a row, and a question after
        // every figure.
        let mut run = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            match step {
                learn_types::Step::Figure { .. } => {
                    run = 0;
                    assert!(matches!(
                        lesson.steps.get(i + 1),
                        Some(learn_types::Step::Question(_))
                    ));
                }
                learn_types::Step::Question(_) => run = 0,
                _ => {
                    run += 1;
                    assert!(run <= 2, "three text steps at {i}");
                }
            }
        }
    }

    #[test]
    fn packing_follows_cons_tres() {
        let mut f = Pack::new(&fig("res-pack"));
        assert!(!f.reached("stranded=1"));
        // A GPU job on the CPU node is refused.
        f.act(&hit("job:0"));
        f.act(&hit("node:0"));
        assert!(f.said.contains("c1 has no GPUs"));
        assert!(f.reached("running=0"));
        // Four memory-hungry trials strand half of g1.
        f.act(&hit("job:1"));
        for _ in 0..4 {
            f.act(&hit("node:1"));
        }
        assert_eq!(f.free(1), (28, 120, 4));
        assert!(f.reached("stranded=1&running=4"));
        assert_eq!(f.stranded(), Some((0, 1)));
        assert!(f.readout().contains("the fine-tune cannot start anywhere"));
        assert!(f.readout().contains("needs 240 GiB, 120 free"));
        assert!(f.draw().contains("28/56 cores, stranded"));
        // A fifth trial still fits; the sixth does not.
        f.act(&hit("node:1"));
        assert_eq!(f.free(1), (21, 30, 3));
        f.act(&hit("node:1"));
        assert!(f.said.contains("needs 90 GiB, 30 free"));
        // Ending a trial frees its memory (the refused sixth never ran).
        f.act(&Action::Press("undo".into()));
        assert_eq!(f.free(1), (28, 120, 4));
        // Trials of LUMI's 60 GB a GCD leave the fine-tune its memory.
        assert_eq!(480 - 4 * 60, 240);
        f.act(&Action::Press("reset".into()));
        assert!(f.runs.is_empty() && f.left[1] == 24);
        // Three trials already strand the fine-tune.
        f.act(&hit("job:1"));
        for _ in 0..3 {
            f.act(&hit("node:1"));
        }
        assert_eq!(f.free(1), (35, 210, 5));
        assert!(f.reached("stranded=1&running=3"));
        assert!(f.readout().contains("needs 240 GiB, 210 free"));
        // Two do not.
        f.act(&Action::Press("undo".into()));
        assert!(!f.reached("stranded=1"));
    }

    #[test]
    fn exclusive_takes_cores_and_gpus_but_not_memory() {
        let mut f = Pack::new(&fig("res-pack"));
        f.act(&Action::Press("exclusive".into()));
        f.act(&hit("job:2"));
        f.act(&hit("node:1"));
        assert_eq!(f.free(1), (0, 464, 0));
        // Nothing else may join it.
        f.act(&Action::Press("exclusive".into()));
        f.act(&hit("job:4"));
        f.act(&hit("node:1"));
        assert!(f.said.contains("held whole"));
        f.act(&hit("node:0"));
        assert_eq!(f.free(0), (126, 248, 0));
        // An exclusive start needs an empty node.
        f.act(&Action::Press("exclusive".into()));
        f.act(&hit("job:2"));
        f.act(&hit("node:0"));
        assert!(f.said.contains("needs c1 empty"));
        let d = f.draw();
        assert!(d.contains("(--exclusive)") && d.contains("1 \u{d7} notebook"));
    }

    #[test]
    fn preprocess_strands_c1_by_memory() {
        let mut f = Pack::new(&fig("res-pack"));
        f.act(&hit("job:3"));
        f.act(&hit("node:0"));
        assert_eq!(f.free(0), (112, 56, 0));
        // Features tasks: three more fit by memory, not 28 by cores.
        f.act(&hit("job:2"));
        for _ in 0..4 {
            f.act(&hit("node:0"));
        }
        assert_eq!(f.free(0), (100, 8, 0));
        assert!(f.said.contains("needs 16 GiB, 8 free"));
    }

    #[test]
    fn binding_places_tasks_by_socket() {
        let mut f = Bind::new(&fig("res-bind"));
        // Block: tasks 0 to 3 on socket 0; tasks 1 and 3 drive GPU 1.
        assert_eq!(
            (0..4).map(|t| f.first_core(t)).collect::<Vec<_>>(),
            vec![0, 2, 4, 6]
        );
        assert!(f.reached("tasks=4&far=2&idle=0"));
        assert!(!f.reached("tasks=4&beside=1&idle=0"));
        assert!(
            f.draw()
                .contains("2 of 4 tasks use the GPU on the other socket")
        );
        // Closest: all beside, but GPU 1 idles.
        f.act(&Action::Pick("gpubind".into(), 1));
        assert!(f.reached("beside=1&idle=1"));
        assert!(!f.reached("beside=1&idle=0"));
        // Cyclic, Slurm's default: the goal.
        f.act(&Action::Pick("dist".into(), 1));
        assert_eq!(
            (0..4).map(|t| f.first_core(t)).collect::<Vec<_>>(),
            vec![0, 8, 2, 10]
        );
        assert!(f.reached("tasks=4&beside=1&idle=0"));
        f.act(&Action::Pick("gpubind".into(), 0));
        assert!(f.reached("tasks=4&beside=1&idle=0"));
        assert!(
            f.draw()
                .contains("Every task is bound beside the GPU it uses.")
        );
        // Unbound: nothing promised.
        f.act(&Action::Pick("cpubind".into(), 0));
        assert!(!f.reached("beside=1"));
        assert!(f.draw().contains("unbound: t0 t1 t2 t3"));
        assert!(f.readout().contains("none of the 4 tasks is bound"));
        // Eight tasks fill both sockets either way.
        let mut g = Bind::new(&fig("res-bind"));
        g.act(&Action::Pick("tasks".into(), 2));
        assert_eq!(g.first_core(7), 14);
        assert!(g.reached("far=4"));
        g.act(&Action::Pick("gpubind".into(), 1));
        assert!(g.reached("tasks=8&beside=1&idle=0"));
        assert!(g.readout().contains("--cpu-bind=cores --gpu-bind=closest"));
    }

    #[test]
    fn the_tree_reclaims_then_kills() {
        let mut f = Tree::new(&fig("res-tree"));
        assert!(!f.reached("killed=1&other=1"));
        assert!(!f.reached("saved=1"));
        let o = f.outcome();
        assert_eq!(o.max, Some(17_179_869_184));
        assert_eq!(o.current, gib(10.25));
        // 16.25 GiB of anonymous memory against 16: killed.
        f.act(&set("anon", 16.0));
        assert!(f.reached("killed=1&other=1"));
        assert_eq!(f.outcome().peak, 17_179_869_184);
        assert!(f.draw().contains("oom_kill 1"));
        assert!(f.draw().contains("StepId=4242.0"));
        assert!(f.readout().contains("OUT_OF_MEMORY"));
        // AllowedRAMSpace=105 saves it.
        f.act(&set("allowed", 105.0));
        assert_eq!(f.limit(), 18_038_862_643);
        assert!(!f.reached("killed=1"));
        // The cache gives way.
        let mut g = Tree::new(&fig("res-tree"));
        g.act(&set("anon", 10.0));
        g.act(&set("cache", 8.0));
        assert!(g.reached("saved=1&killed=0"));
        let o = g.outcome();
        assert!((o.kept - 5.75).abs() < 1e-9);
        assert_eq!(o.current, 17_179_869_184);
        assert!(g.draw().contains("Cache reclaimed"));
        // 15.5 anonymous still survives; 16 does not.
        g.act(&set("anon", 15.0));
        assert!(g.reached("saved=1"));
        // No constraint: no limit, nothing killed.
        g.act(&Action::Press("constrain".into()));
        assert!(g.reached("over=1&killed=0&constrain=0"));
        assert!(g.draw().contains("memory.max      max"));
        assert!(g.readout().contains("more than its request"));
        g.act(&set("allowed", 117.0));
        assert_eq!(g.allowed, 115);
    }

    #[test]
    fn sharing_a_gpu() {
        let mut f = Share::new(&fig("res-share"));
        assert!(!f.reached("victim=1"));
        f.act(&set("mem", 28.0));
        assert!(!f.reached("victim=1"));
        f.act(&set("mem", 32.0));
        assert!(f.reached("victim=1&model=shard:1"));
        assert_eq!(f.victims(), 1);
        assert!(f.draw().contains("CUDA out of memory: FAILED"));
        f.act(&set("mem", 44.0));
        assert_eq!(f.victims(), 2);
        f.act(&set("mem", 56.0));
        assert_eq!(f.victims(), 3);
        // MPS fences compute, not memory.
        f.act(&Action::Pick("model".into(), 3));
        assert!(f.reached("victim=1&model=mps:25"));
        assert!(f.draw().contains("25% each"));
        // dmem: trial 1 stops at its slice; no one else fails.
        f.act(&Action::Pick("model".into(), 2));
        assert!(f.reached("capped=1&victim=0"));
        assert!(f.readout().contains("16 GiB slice"));
        // Whole GPUs: the others wait.
        f.act(&Action::Pick("model".into(), 0));
        assert!(!f.reached("victim=1"));
        assert_eq!(f.fates()[1], Fate::Pending);
        assert!(f.readout().contains("wait in the queue"));
    }

    #[test]
    fn every_figure_draws_with_hits_and_labels() {
        let pack = Pack::new(&fig("res-pack")).draw();
        assert!(pack.contains(r#"data-hit="job:0""#) && pack.contains(r#"data-hit="node:1""#));
        assert!(pack.contains("fine-tune") && pack.contains("365 left"));
        let bind = Bind::new(&fig("res-bind")).draw();
        assert!(bind.contains("socket 1, NUMA node 1") && bind.contains("GPU 1, Cores=8-15"));
        assert!(bind.contains("--distribution=block:block"));
        let tree = Tree::new(&fig("res-tree")).draw();
        assert!(tree.contains("job_4242") && tree.contains("34359738368"));
        assert!(tree.contains("cpuset.cpus.effective  0-3"));
        let share = Share::new(&fig("res-share")).draw();
        assert!(share.contains("--gres=shard:1") && share.contains("wants 12 GiB"));
    }
}
