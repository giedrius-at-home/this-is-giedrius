# Assignments: "Schedulers: Slurm and Kubernetes" (course id `schedulers`)

> **Machines:** read `learn/authoring/laptops.md` first. It gives the learner's three machines as they are (`laptopone`, `laptoptwo`, `laptopthree`; two small GPUs, not three) and overrides any older names or GPU assumptions below.

Nine lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
parameter name, default and rule yourself against a primary source of
ONE named release, the one this file pins:

- **Slurm 26.11** (26.11.0, tagged 24 November 2026; the newest major
  release; https://github.com/SchedMD/slurm/releases). Its
  documentation is https://slurm.schedmd.com/, whose navigation bar
  says "26.11": `slurm.conf.html`, `cgroup.conf.html`, `gres.html`,
  `priority_multifactor.html`, `fair_tree.html`, `sched_config.html`,
  `reservations.html`, `accounting.html`, `quickstart_admin.html`, and
  each command's own page. Where documentation and source disagree,
  follow the source at tag `slurm-26-11-0-1` and say so. Defaults
  already looked up for this outline on `slurm.conf.html` (26.11):
  `SchedulerType=sched/backfill`, `SelectType=select/cons_tres` with
  `CR_Core_Memory`, `PriorityType=priority/multifactor`,
  `PriorityDecayHalfLife=7-0`, `PriorityMaxAge=7-0`,
  `PriorityCalcPeriod=5` (minutes), every `PriorityWeight*` 0,
  `PriorityUsageResetPeriod=NONE`, `bf_interval=30`, `bf_window=1440`
  (minutes), `bf_resolution=60`, `bf_max_job_test=500`,
  `bf_job_part_count_reserve=0` ("will reserve resources for any
  pending job"), `default_queue_depth=100`, `sched_interval=60`,
  `MessageTimeout=10`, `SlurmctldTimeout=120`, `SlurmdTimeout=300`,
  `MinJobAge=300`, `MaxJobCount=10000`, `DefMemPerCPU=0` (unlimited),
  `ReturnToService=0`, `StateSaveLocation=/var/spool`, `TaskPlugin`
  unset. On `cgroup.conf.html` (26.11): `CgroupPlugin=autodetect`,
  every `Constrain*` "no", and "cgroup/v1 plugin is deprecated".
  Re-read each before you state it: these are leads, not quotes.
- **Kubernetes 1.37** (1.37.4, 8 December 2026;
  https://kubernetes.io/releases/). 1.38.0 is planned for 16 December
  2026 (https://www.kubernetes.dev/resources/release/): if it has come
  out when you write, keep 1.37 and read its documentation at the
  archived `v1-37` site (writer must verify that address); say so.
  Release posts: https://kubernetes.io/blog/2026/08/26/kubernetes-v1-37-release/,
  https://kubernetes.io/blog/2026/09/03/kubernetes-v1-37-dra-updates/,
  https://kubernetes.io/blog/2026/09/08/kubernetes-v1-37-advancing-workload-aware-scheduling/.
- **Kueue v0.21.0** (https://github.com/kubernetes-sigs/kueue/releases;
  documentation at https://kueue.sigs.k8s.io/ with "v0.21" picked in
  its version selector, not `main`).
- **Volcano v1.16.1** (https://github.com/volcano-sh/volcano/releases;
  documentation https://volcano.sh/en/docs/, archived per version).
- **NVIDIA device plugin v0.20.2**
  (https://github.com/NVIDIA/k8s-device-plugin/releases), **GPU Operator
  v26.7.3** (https://github.com/NVIDIA/gpu-operator/releases), **NVIDIA
  DRA driver for GPUs v0.5.1**
  (https://github.com/NVIDIA/k8s-dra-driver-gpu/releases; its tags jump
  from v25.12.0 to v0.4.0: writer must verify which is current before
  citing it).
- **Spack v1.2.2** (20 July 2026; https://github.com/spack/spack/releases),
  **EasyBuild 5.4.2** (https://github.com/easybuilders/easybuild/releases),
  **Lmod 9.5.1** (https://github.com/TACC/Lmod/releases),
  **Apptainer 1.6.0** (1 December 2026;
  https://github.com/apptainer/apptainer/releases; user guide
  https://apptainer.org/docs/user/latest/, which says "1.6").

Where an outline and a source disagree, the source wins; say so in
your report.

This is the first course of the stage "Infrastructure". So far he has
been a user of other people's schedulers without the word: Databricks
picks his machines, Spark's driver hands tasks to executors (the course
"Distributed dataflow", whose lab was "A cluster on one machine"). Here
he learns to ask a real cluster for machines, to predict when his job
will start and why it has not, and then to run the scheduler himself.
The courses before this one that you may lean on by name (do not
re-teach them): "Fluent Linux" (`linux.processes`, `linux.memory`,
`linux.services` for systemd, `linux.containers` for namespaces and
cgroups, and its build "A container runtime"), "Distributed dataflow",
and the stage "Compute at scale" ("Parallel programming" with MPI ranks,
"GPUs", "Distributed training", "Inference serving"; being written now:
name its lessons by their titles in `map.rs`, never quote them). After
this course he can write a batch script that asks for exactly what a
job needs, compute a job's priority and say whether backfill will start
it, read a cgroup's limits and say why a job was killed, follow a job
through Slurm's daemons, explain what Kubernetes' scheduler and
controllers do and how GPUs and batch quotas are added to it, build a
software stack and a container that run on a site he does not own, and
he has run Slurm on his own machines and written a backfill scheduler.

What is and is not on this machine (the shared server, Ubuntu 26.04 on
ARM, 2 cores; checked on 9 December 2026): no Slurm, no Kubernetes, no
GPU, no Spack, EasyBuild, Lmod or Apptainer, no Docker, no root, and
nothing may be installed. What IS here and may be run for real, small:
cgroup v2 (`stat -fc %T /sys/fs/cgroup` prints `cgroup2fs`; controllers
`cpuset cpu io memory hugetlb pids rdma misc dmem`), and
`systemd-run --user --scope -p MemoryMax=50M …` puts a command in a
cgroup of its own whose `memory.max` reads `52428800`; `/proc`, `/sys`,
`python3` and Rust. Unprivileged user namespaces are refused
(`kernel.apparmor_restrict_unprivileged_userns` is 1; `unshare --user
--map-root-user id` fails with "write failed /proc/self/uid_map:
Operation not permitted"): a fact for the Apptainer lesson, not a thing
to get round. So every command for Slurm, Kubernetes, the GPU stack,
Spack, EasyBuild, Lmod or Apptainer is written from the named release's
documentation, marked **not run** in the lesson's text where it is
shown, listed in your report under "not run", and shown with no output
you did not see: where output matters, describe in words what the
documentation says it holds, or show the documentation's own example
and say that it is the documentation's. What you CAN compute, compute:
a figure that models a queue, a priority, a cgroup, a daemon or a
control loop runs its own rules, stated in its caption as a model, and
those rules are the documented ones.

Files are `crates/learn-content/src/schedulers/<file>.rs`; lesson ids
are `schedulers.<name>` (`Lesson::new("schedulers", "<name>", ...)`).

The example sites are European. **Snellius**, the Dutch national
supercomputer at SURF: partitions `rome`, `genoa`, `fat_rome`,
`fat_genoa`, `gpu_a100`, `gpu_h100` (from SURF's knowledge base page on
MATLAB Parallel Server); accounting in SBUs, where one core of a thin
node for one hour is 1 SBU (SURF's call for proposals 2025,
https://www.surf.nl/files/2025-01/call-for-proposals-rekentijd-2025-nl.pdf)
and an H100 GPU is charged 192 SBU an hour (NWO's call for proposals
2024 and the Staatscourant of 19 December 2023); a minimum allocation
of 16 cores on most partitions and 24 on Genoa; `accinfo` to read a
budget. SURF's page "Snellius partitions and accounting" refused this
outline's fetch (HTTP 401): **writer must verify every Snellius number
on SURF's own current pages before using it, and drop what cannot be
found.** **LUMI**, the EuroHPC system in Kajaani, Finland, whose
documentation is public and was read for this outline
(https://docs.lumi-supercomputer.eu/): partitions allocated by node
(`standard`, `standard-g`, `largemem`) and by resources (`small`,
`small-g`, `debug`, `dev-g`, `lumid`); billing in CPU-core-hours,
GPU-hours and TB-hours, where `standard` bills 128 core-hours a node an
hour whatever the job uses, `small` bills the larger of the cores and
the 2 GB slices of memory, and on LUMI-G one GPU-hour is one MI250X
module (two GCDs) for an hour; its software stacks `LUMI/24.03` and
others, built with EasyBuild, `EasyBuild-user`, and Spack offered as is
(`spack-cpu`, `spack-gpu`). JUPITER (Jülich) and the other EuroHPC
systems may be named; any fact about them is writer must verify.

The running example is the stage's table `trips` grown up: a team at a
Dutch university, with a Snellius allocation, that (1) rebuilds
features from `trips` every night as a job array of 365 tasks, one a
day of data, each 4 cores, 16 GB and about 20 minutes; (2) fine-tunes a
model once a week on one node with 4 GPUs for about 10 hours; (3) runs
a sweep of 24 one-GPU trials of about an hour; (4) opens an interactive
notebook now and then. Two groups share the allocation, `mobility` and
`vision`, with fair-share shares he can set. In the Kubernetes lessons
the same four workloads move to a company cluster. Use it where it
fits; use another where it does not. Runtimes are the example's, not
measurements.

## 1. jobs.rs · `schedulers.jobs` · prefix `job-` · "A job, a queue, a partition"

Cover: why a shared cluster needs a scheduler at all: many users, fewer
machines, jobs that need many machines at once, and machines that must
not be oversubscribed (the contrast with his laptop's process scheduler,
`linux.processes`, which time-slices: a batch scheduler space-shares
whole cores, memory and GPUs for a stated time); the words, from
Slurm's own overview: a node, a partition (a set of nodes with limits,
a queue in other systems), a job (an allocation for a time), a job
step (`srun` inside the allocation), a task; a batch script: the
`#SBATCH` lines as options, the script as what runs on the first node
of the allocation; `sbatch`, `srun`, `salloc`, `squeue`, `sinfo`,
`scontrol show job`, `scancel`, `sacct`; the options that matter
(`--partition`, `--time`, `--nodes`, `--ntasks`, `--cpus-per-task`,
`--mem` against `--mem-per-cpu`, `--gpus`/`--gres`, `--array` with
`%` throttling, `--dependency`), each from the 26.11 `sbatch` page;
the time limit as a promise the scheduler plans with and the hard kill
at its end (`TIMEOUT`), so too short loses the work and too long waits
longer (the reason is the next lesson); job states from `squeue`'s
page (`PENDING`, `RUNNING`, `COMPLETING`, `COMPLETED`, `FAILED`,
`TIMEOUT`, `CANCELLED`, `OUT_OF_MEMORY`, `NODE_FAIL`) and the pending
reasons he will see first (`Priority`, `Resources`, `Dependency`,
`ReqNodeNotAvail`, a limit of his association): what each tells him to
do; node states in `sinfo` (`idle`, `mix`, `alloc`, `drain`, `down`);
partitions as policy: `MaxTime`, `DefaultTime`, `Default=YES`,
`PriorityTier`, node-exclusive against shared (LUMI's two kinds, from
its page, and Snellius's partitions by name); what a job costs:
Snellius's SBUs and LUMI's billing rules worked on the running example
(a whole-node partition bills the node even for one core: LUMI's own
example, 16 nodes for 12 hours is 24 576 core-hours); job arrays: one
submission, many tasks, `SLURM_ARRAY_TASK_ID`, and why 365 array tasks
are kinder to the controller than 365 jobs; the same nightly feature
build as he would have written it for Databricks, in a paragraph.
Figures: `job-script` (a batch script built from option chips: nodes,
tasks, cores a task, memory, GPUs, time, partition; the figure shows
the allocation it asks for on a drawing of four nodes of a stated
shape, and refuses what no node can hold with Slurm's reason; goals: a
request for the 4-GPU fine-tune that fits one node; one that asks for
more memory than any node has); `job-states` (one job's life as a state
machine: he submits, the figure's cluster frees resources, the job runs,
and he can cancel it, let it pass its time limit, exceed its memory or
lose its node; the state and the `sacct` exit code at each step;
goals: reach `TIMEOUT`; reach `OUT_OF_MEMORY`); `job-cost` (partition
picked from a model of LUMI's and Snellius's rules, cores, memory, GPUs
and hours: the units billed under each rule, with the rule shown;
goals: the request on a by-resources partition whose memory, not its
cores, sets the bill; the request for which a node-exclusive partition
costs eight times what the job uses); `job-array` (365 tasks, a
throttle `%k` he sets, and a stated number of free slots: tasks running,
waiting and done over the night as a simple model; goal: the smallest
throttle that still finishes by 06:00).
Calculations: core-hours and SBUs of a job (state the rule and its
source); the bill on a node-exclusive partition against the cores used;
the wall time of an array with a throttle; nodes a request needs; the
memory a job gets from `--mem-per-cpu` and its cores.
Run here: nothing of Slurm. The arithmetic of the figures; every
`sbatch` script and command is from the 26.11 pages and marked not run.
Next: who goes first.

## 2. backfill.rs · `schedulers.backfill` · prefix `bf-` · "Priority, fair share and backfill"

Cover: the queue is ordered by priority, and with `priority/multifactor`
(the 26.11 default) a job's priority is a weighted sum of factors, each
between 0 and 1: give the formula exactly as `priority_multifactor.html`
states it (site factor, age, association, fair share, job size,
partition, QOS, TRES, less `nice`), and that every weight defaults to 0,
so an unconfigured cluster is first in, first out; age: grows with
time pending and is capped at `PriorityMaxAge`; fair share: a group's
share against its usage, where usage decays with a half-life
(`PriorityDecayHalfLife`, 7 days by default; recomputed every
`PriorityCalcPeriod`), so that last month's heavy use is forgiven and
yesterday's is not; the classic formula (the fair-share factor as
2^(−U/S), from the page) and Fair Tree, the algorithm used unless
`PriorityFlags=NO_FAIR_TREE` (from `fair_tree.html`: Level Fair at each
level of the account tree, ranking, and the factor as rank over the
number of users; worked on the two groups of the example); `sshare`
and `sprio` to read all of it; then the scheduler: the main loop
(event-triggered and every `sched_interval`, up to
`default_queue_depth` jobs) starts jobs in priority order and stops at
the first that cannot start, so a big job at the head holds up the
machine; backfill (`sched/backfill`, every `bf_interval` seconds, up to
`bf_max_job_test` jobs, looking `bf_window` minutes ahead at
`bf_resolution`): plan when each pending job can start from the TIME
LIMITS of the running ones, reserve, and start a lower job now only if
it does not delay the expected start of any higher one; EASY
(reservation for the first job only) against conservative (a
reservation for every job), from the literature (Lifka's EASY; Mu'alem
and Feitelson 2001: cite them), and where Slurm sits: by default
`bf_job_part_count_reserve=0` reserves for every pending job it tests,
which is conservative within the queue depth, and setting it to 1
reserves only for the top job of each partition (verify both readings
against the 26.11 page and the source of `backfill.c` before you state
them); why a short honest `--time` starts sooner, shown by the figure,
and why jobs that end early leave holes the next backfill pass fills;
starvation and how reservations prevent it; `squeue --start` as the
scheduler's own estimate, and why it moves.
Figures: `bf-chart` (the core of the course: a node-by-time chart of
eight nodes with running jobs drawn to their time limits, a queue of
five waiting jobs in priority order, and the backfill pass played step
by step under EASY or conservative, picked; he drags a small job's
nodes and time limit and sees whether it starts now, and if so that the
head job's reservation has not moved; goals: a job that backfills under
EASY but not under conservative; a time limit one minute too long to
backfill); `bf-early` (the same chart where running jobs end before
their limits at times he sets: the holes, and the next pass that fills
them; goal: an early end that lets the head job start before its
reservation); `bf-factors` (the multifactor sum with weights he sets
and five jobs of stated age, size, partition and group: their
priorities and the order; goal: weights under which the 4-GPU
fine-tune passes the sweep); `bf-share` (the two groups' usage over
four weeks with a half-life he sets: the decayed usage and the
fair-share factor of each, by the classic formula and by Fair Tree;
goal: the half-life after which a group that used the machine in week
one is level again by week three).
Calculations: a job's priority from weights and factors; decayed usage
after n periods (0.5 to the power of elapsed over half-life); the
fair-share factor of a group; whether a job backfills given the
chart; the start time of the head job's reservation; jobs tested in one
backfill pass against `bf_max_job_test`.
Run here: nothing of Slurm. The figures' planner is checked by unit
tests against hand-worked charts; `sprio` and `sshare` output, if
shown, is the documentation's example and is said to be.
Next: what a job is given, and how it is held to it.

## 3. resources.rs · `schedulers.resources` · prefix `res-` · "Resources: cores, memory, GPUs, cgroups"

Cover: what `select/cons_tres` with `CR_Core_Memory` (the 26.11
default) allocates: cores and memory as consumable resources, so jobs
share a node; trackable resources (TRES) and generic resources (GRES:
GPUs, with `GresTypes`, the node's `Gres=` and `gres.conf` with
`AutoDetect=nvml`, which needs Slurm built against NVML); sockets,
cores and hardware threads as Slurm counts them (`CPUs`, `Sockets`,
`CoresPerSocket`, `ThreadsPerCore` on the node line) and why
`--cpus-per-task` on a node with hyper-threads gives cores or threads
(from the 26.11 pages: state the rule exactly); binding tasks to cores
(`--cpu-bind`) and GPUs to the cores near them (`Cores=` in
`gres.conf`, `--gpu-bind`), with the tie to "Performance engineering"
on memory bandwidth and to NUMA in a paragraph; how the allocation is
enforced: `TaskPlugin=task/cgroup,task/affinity` and `cgroup.conf`
(`CgroupPlugin=autodetect`, `ConstrainCores`, `ConstrainRAMSpace`,
`ConstrainSwapSpace`, `ConstrainDevices`, `AllowedRAMSpace`; every
`Constrain*` is off by default in 26.11: a site must switch them on);
the cgroup v2 tree Slurm makes on a node (from `cgroup_v2.html`: the
`system.slice`/`slurmstepd.scope` layout, a job's cgroup, a step's
under it), and what each file holds (`cpuset.cpus.effective`,
`memory.max`, `memory.events` with its `oom_kill` count, `memory.peak`,
`devices` done with eBPF in v2), building on `linux.containers`; what
happens when a job exceeds its memory: the kernel's OOM killer inside
the cgroup, the step marked `OUT_OF_MEMORY`, and `sacct`'s `MaxRSS`
against `ReqMem`; when it exceeds its cores: nothing dies, it is slowed;
when it touches a GPU it was not given: `ConstrainDevices` hides the
device; `--exclusive`, and memory as the resource users most often get
wrong, with `seff`-style efficiency computed by hand from `sacct`
fields; GPU sharing on Slurm: `gres/mps` and `gres/shard` (from
`gres.html`: shards do not fence memory by default; MIG as typed GPUs
with `AutoDetect=nvml`, no dynamic MIG); macOS has no cgroups, so this
lesson's commands are for his Linux machines.
Figures: `res-pack` (two nodes of stated cores, memory and GPUs and a
queue of jobs from the example; he packs them by pressing, and the
figure enforces cons_tres rules: what fits, the cores idle because the
memory is gone; goal: a job that cannot start although half the cores
are idle); `res-tree` (a cgroup v2 tree of a node with two jobs and
their steps: he raises a step's memory use and the figure follows the
kernel's model as stated in its caption: `memory.current` against
`memory.max`, reclaim, then an OOM kill counted in `memory.events`;
goals: an OOM kill of one step that leaves the other job running; a
job that stays under its limit only because its page cache is
reclaimed); `res-bind` (a node of two sockets with cores, memory and
two GPUs, and a job's tasks placed under `--cpu-bind` and `--gpu-bind`
choices: tasks on the far socket from their GPU are marked; goal: a
binding with every task beside its GPU); `res-share` (one GPU shared
by four jobs under three models: whole GPU, shard, MPS percentage:
what each job is promised and what nothing stops it taking; goal: the
setting in which one job's memory use can crash another).
Calculations: jobs a node holds by cores and by memory; idle cores
stranded by memory; a job's efficiency from `sacct` fields given as
numbers; memory a step may use under `AllowedRAMSpace`; bytes of
`memory.max` for a request.
Run here: yes, small. `systemd-run --user --scope -p MemoryMax=50M …`
and reading `memory.max`, `memory.events`, `memory.peak` and
`/proc/self/cgroup` from inside the scope, with a program that
allocates a little past the limit; show the real output, and say that
Slurm builds the same files with its own names, which are from the
26.11 documentation and not run.
Next: the machinery that does all this.

## 4. daemons.rs · `schedulers.daemons` · prefix `slurm-` · "Slurm from the inside: daemons and their state"

Cover: the parts and what each owns, from `quickstart_admin.html` and
`overview.html` of 26.11: `slurmctld` (the controller: the queue, the
node table, the scheduling loops; its state written under
`StateSaveLocation` so that a restart loses nothing; a backup
controller and `SlurmctldTimeout`), `slurmd` (one a node: registers,
launches, reports; `SlurmdTimeout` before the controller marks a
silent node `DOWN`), `slurmstepd` (one a step, the parent of the user's
processes and the keeper of its cgroup), `slurmdbd` (accounting in
MariaDB or MySQL: associations, limits, usage for fair share, job
records; the controller queues records while it is away), `slurmrestd`
in a sentence; authentication: MUNGE (one shared key on every machine,
clocks in step) and Slurm's own `auth/slurm` with `slurm.key` (from
`authentication.html`: say which 26.11 recommends); one `slurm.conf`
on every node, or configless mode (`SlurmctldParameters=enable_configless`);
the ports (`SlurmctldPort`, `SlurmdPort`, `AccountingStoragePort`
and `slurmdbd.conf`'s `DbdPort`) and their defaults; the life of a job as messages: `sbatch` to `slurmctld`,
scheduled, a launch request to the first node's `slurmd`, a
`slurmstepd`, the script, `srun` steps fanned out, completion back,
the epilogue, the record to `slurmdbd`; what each failure does: a
`slurmd` that stops (the node goes `DOWN` after the timeout, its jobs
are requeued or failed by policy), the controller that stops (running
jobs go on; nothing new starts; a restart reloads the state), the
database that stops (jobs run; records wait in the controller up to a
limit: find its name), an expired MUNGE credential or a clock skew;
`ReturnToService` and why a node stays `DOWN` after a reboot by
default; `scontrol reconfigure` against a restart; upgrades: the order
(`slurmdbd`, then `slurmctld`, then `slurmd`) and how many older
releases may talk to a newer one (from `upgrades.html` of 26.11); the
tie to `linux.services`: each daemon is a systemd unit; `sdiag` for the
scheduler's own statistics (backfill cycle time, jobs tested).
Figures: `slurm-life` (the daemons as boxes and one job's messages as a
numbered sequence he steps through; at any step he may stop a daemon
or break MUNGE; the figure plays the documented consequence and says
what `squeue` and `sinfo` would show; goals: stop a daemon and have the
job still finish; stop one and have the job requeued); `slurm-down`
(a node that stops answering on a time line with `SlurmdTimeout` and
`MessageTimeout` he sets: when the controller marks it, what happens to
its job; goal: the timeout that marks it within three minutes);
`slurm-state` (the controller's state as files, restarted at a moment
he picks: which jobs and nodes survive and which `sacct` records are
still queued for `slurmdbd`; goal: a restart that loses no job);
`slurm-upgrade` (three daemons at versions he sets: which pairs may
talk, by the rule in `upgrades.html`; goal: the upgrade order that
never stops the cluster).
Calculations: seconds until a silent node is marked down; records
queued while the database is away at a stated job rate; which versions
may talk to which; the messages of a job with n steps on m nodes.
Run here: nothing. The message sequence is from the 26.11 documentation
(name the pages); if a step is inferred from the source, say which
file at tag `slurm-26-11-0-1`. The lab is where he sees these daemons.
Next: the other kind of scheduler.

## 5. kubernetes.rs · `schedulers.kubernetes` · prefix `k8s-` · "Kubernetes: pods, the scheduler, the control loop"

Cover: a different design from the same problem: Slurm runs jobs to an
end; Kubernetes keeps a declared state true for ever, and a batch job
is one kind of declaration; the API server and etcd as the one store of
desired and observed state; objects (`Pod`, `ReplicaSet`, `Deployment`,
`Job`, `Node`) with `spec` and `status`; controllers as loops that
watch and reconcile (level-triggered, not edge-triggered: say what
that buys after a missed event); the kubelet as a node's controller
for its pods; the scheduler as one more controller: it watches for
pods with no `nodeName`, picks a node and binds; the scheduling
framework of 1.37 (`scheduling-framework` page): the queue (`activeQ`,
backoff, unschedulable), PreFilter, Filter (resources requested
against allocatable, taints and tolerations, node affinity, volume
limits), PostFilter (preemption), PreScore, Score (the default plugins
and `NodeResourcesFit`'s strategies `LeastAllocated`, `MostAllocated`,
`RequestedToCapacityRatio`; which is default in 1.37), NormalizeScore,
Reserve, Permit, PreBind, Bind; requests against limits, and the QoS
classes `Guaranteed`, `Burstable`, `BestEffort` (the cgroups of lesson
3 once more: a limit is a `memory.max`); `PriorityClass` and
preemption; the `Job` object (`completions`, `parallelism`,
`backoffLimit`, indexed jobs) for the nightly feature build; what the
default scheduler does not do: no queue of jobs with quotas, no
fair share, no gang (all pods or none), no reservation in the future,
no backfill: one pod at a time, now or not; the workload-aware and gang
scheduling work in 1.37 (the release post of 8 September 2026: name
each feature, its stage and its gate from the documentation, nothing
from the post's title alone); Slurm and Kubernetes side by side in a
table of ten rows.
Figures: `k8s-loop` (a `ReplicaSet` of desired 3 and the pods that
exist, a controller he steps; he kills a pod, deletes the controller's
watch event, scales to 5: the loop converges each time; goal: a missed
event that a level-triggered loop still repairs); `k8s-score` (five
nodes with allocatable CPU, memory, taints and labels, and a pod he
writes with requests, tolerations and affinity; the Filter plugins
strike nodes with the reason, then Score ranks the rest under the
strategy he picks; goals: a pod no node passes; the strategy that
packs two pods onto one node); `k8s-qos` (pods with requests and
limits he sets, the class each gets, and under node memory pressure
the kubelet's eviction order as its documentation states it; goals: a
pod that is `Guaranteed` though it sets only limits; predict the
eviction order of four pods before raising the pressure); `k8s-gang` (a distributed training job of four pods on a cluster
with room for three, under the default scheduler and under a gang
rule: pods placed one by one and stuck holding GPUs; goal: the
deadlock of two half-placed jobs).
Calculations: the score of a node under `LeastAllocated` for stated
requests (formula from the plugin's documentation or source at
v1.37.4); pods placed before a gang deadlocks; the QoS class of a pod;
replicas after a sequence of events.
Run here: nothing (no cluster, no `kubectl`). Manifests are from the
1.37 API reference; output is described, not shown. Say once where he
can try it: `kind` or `k3s` on his laptop, as the documentation of
each says (name versions), not run.
Next: GPUs, which Kubernetes did not know about.

## 6. gpus.rs · `schedulers.gpus` · prefix `kgpu-` · "GPUs in Kubernetes"

Cover: a GPU is not a native resource; the device plugin API: a
plugin on each node registers with the kubelet and advertises an
extended resource (`nvidia.com/gpu`), counted in whole units, requested
in `limits`, never overcommitted, and the kubelet asks the plugin to
attach the device to the container; what the NVIDIA stack on a node is
(driver, NVIDIA Container Toolkit, device plugin, GPU feature
discovery labels, DCGM exporter, MIG manager) and how GPU Operator
v26.7.3 installs it as one Helm release (components from its
documentation); sharing one GPU, from the device plugin v0.20.2
documentation: time-slicing (`sharing.timeSlicing` with `replicas`:
the GPU is advertised n times; no memory or fault isolation),
MPS (`sharing.mps`: concurrent kernels, a memory limit per client:
state what is and is not isolated), and MIG on the GPUs that have it
(A100, H100: hardware partitions with their own memory and compute;
the `single` and `mixed` strategies and the resource names each
produces; profiles such as `1g.10gb`, from NVIDIA's MIG user guide for
a named GPU); his two Acer GPUs are consumer cards without MIG: say so
once; Dynamic Resource Allocation: `DeviceClass`, `ResourceSlice`
(what a driver publishes), `ResourceClaim` and `ResourceClaimTemplate`
with CEL selectors over device attributes, the scheduler allocating
devices as it places the pod; GA since 1.34 as `resource.k8s.io/v1`,
and in 1.37 extended-resource requests served by DRA graduating to GA
(the DRA post of 3 September 2026; name every other DRA feature's stage
in 1.37 from the feature-gate page, not from memory: partitionable
devices, consumable capacity, prioritized lists, device taints, admin
access); the NVIDIA DRA driver as the DRA path for GPUs (its release:
writer must verify); topology: GPUs a training pod needs on one node
and on NVLink, and what the scheduler knows of it (the tie to
"Distributed training"); Slurm's GRES against Kubernetes' two ways,
in a table.
Figures: `kgpu-share` (one GPU and four pods under whole-GPU,
time-slicing with replicas he sets, MPS and a MIG layout he picks for a
stated GPU: pods placed, memory each may use, what a misbehaving pod
does to the others; goals: a fifth pod that fits only under
time-slicing; the layout where a crashing pod harms no one); `kgpu-mig`
(a GPU's slices as a grid he partitions into profiles under the rules
of the named GPU's MIG guide: legal and illegal layouts; goal: a layout
that serves the sweep's 24 trials on as few GPUs as the profiles
allow); `kgpu-dra` (a pod's `ResourceClaim` with a selector he edits,
and three nodes' `ResourceSlice`s with attributes: the devices that
match, the allocation, and the same request written as an extended
resource; goal: a selector that only one node can satisfy);
`kgpu-pack` (the sweep and the fine-tune on four nodes of four GPUs,
placed by score with or without a rule that keeps a node's GPUs
together; goal: a placement that leaves no node with four free GPUs,
so the fine-tune cannot start).
Calculations: GPUs advertised under time-slicing; slices of a profile
per GPU; GPU-hours of the sweep under each sharing model at a stated
speed-down (stated as the model's); pods placed before fragmentation
blocks a 4-GPU pod.
Run here: nothing. Every YAML and `helm` command from the named
releases' documentation, not run.
Next: queues and quotas on Kubernetes.

## 7. batch.rs · `schedulers.batch` · prefix `kq-` · "Batch on Kubernetes: Kueue and Volcano"

Cover: what batch needs that lesson 5 showed missing: a queue, quotas
per team, borrowing, fair sharing, all-or-nothing admission; Kueue
v0.21's answer, from its concept pages at that version: it does not
place pods, it decides when a workload may start (admission) and lets
the default scheduler place them; `ResourceFlavor` (a kind of node,
such as H100 nodes or spot nodes), `ClusterQueue` (quota per flavor
and resource: `nominalQuota`, `borrowingLimit`, `lendingLimit`; the
queueing strategy and its values), `LocalQueue` (a team's door into a
cluster queue), cohorts (cluster queues that lend each other unused
quota), preemption (its policy fields and values, names from the
API reference), fair sharing with weights, `WorkloadPriorityClass`,
admission checks, topology-aware scheduling; how a Job is suspended
until admitted (`suspend: true`) and resumed; which job kinds it
integrates (Job, JobSet, the training operator's kinds, RayJob, plain
pods: from its list); Volcano v1.16.1's answer, a scheduler of its own:
`PodGroup` with `minMember` (gang), `Queue` with `weight`,
`capability`, `deserved` and reclaim, the scheduling session's actions
(`enqueue`, `allocate`, `preempt`, `reclaim`, `backfill`) and plugins
(`gang`, `priority`, `drf`, `proportion`, `capacity`, `binpack`): names
from its documentation; Kueue against Volcano: admission in front of
the default scheduler against a replacement scheduler, and what each
costs to run; how the 1.37 workload-aware scheduling features change
the picture (Kueue's page on it lists combinations to avoid: say
which); the two Slurm-on-Kubernetes projects in a sentence each, only
if found in their own documentation; Slurm's fair share and backfill
against these, in a table: which has reservations into the future
(say plainly where none does).
Figures: `kq-borrow` (two cluster queues, `mobility` and `vision`, in
one cohort, with nominal quota and borrowing and lending limits he
sets, and workloads arriving over a day: admitted, borrowing, waiting,
and preempted when the lender wants its quota back; goals: a borrowed
workload preempted by reclaim; limits under which `vision` never waits
while `mobility` is idle); `kq-admit` (a workload's path: created,
suspended, quota reserved, admission checks passed, admitted, pods
scheduled: he fails a check or removes quota; goal: a workload that
holds quota but is not admitted); `kq-gang` (the deadlock of lesson 5
replayed under Volcano's gang plugin and under Kueue's admission:
which avoids it and how; goal: two jobs that both start in turn);
`kq-drf` (dominant resource fairness over CPU and GPU for three teams
with stated demands, step by step as DRF allocates: each team's
dominant share; goal: predict the next allocation three times).
Calculations: quota available to a cluster queue with borrowing; the
dominant share of a team; workloads admitted under a quota; GPUs
reclaimed when a lender returns.
Run here: nothing. All manifests and fields from the v0.21 and v1.16.1
documentation and API references, not run.
Next: the software a job runs.

## 8. stacks.rs · `schedulers.stacks` · prefix `stk-` · "Software stacks: modules, Spack, EasyBuild"

Cover: why a cluster cannot `apt install` for its users: hundreds of
packages in several versions, built for its CPUs and its interconnect,
side by side; environment modules: a module file changes `PATH`,
`LD_LIBRARY_PATH` and friends; Lmod 9.5.1 (`module avail`, `load`,
`spider`, `purge`, the hierarchy in which a compiler and an MPI open
the modules built with them; what `module spider` finds that `avail`
does not); site stacks by the year: LUMI's `LUMI/24.03` with its
partition modules (from LUMI's page) and Snellius's yearly
environments (writer must verify their names on SURF's pages); Spack
v1.2.2: a package is a recipe (`package.py`) with versions, variants
and dependencies; a spec (`hdf5@1.14 +mpi ^openmpi`) and its syntax;
concretisation: the solver turns an abstract spec into a concrete DAG,
each node with version, variants, compiler and target; the hash and the
install prefix; environments (`spack.yaml`, `spack.lock`) and
`spack install` from a lock; reuse of installed and binary-cache
packages and why concretisation then differs; compilers as
dependencies (the change in v1.0: say what it was from the v1.0 release
notes); EasyBuild 5.4.2: an easyconfig per package and toolchain
(`foss`, `intel`) with fixed versions, a common toolchain generation
(`2025a` and the like), modules generated for Lmod; Spack against
EasyBuild: a solver over many choices against curated fixed sets; the
EESSI stack as the European shared stack in a paragraph (from its own
documentation); `--march`, targets and why a binary built for Genoa
may not run on Rome (the tie to "Performance engineering" on SIMD);
a Python environment on a cluster: venv on top of a module, and why
`pip install` into the home directory goes wrong; how the learner's
own Rust binaries fit (statically linked, one target).
Figures: `stk-concretise` (a small package graph of six packages with
versions, variants and conflicts as the model's own recipes, and an
abstract spec he edits; the figure concretises by the stated rules,
draws the DAG and the hash prefix, and reports a conflict it cannot
solve; goals: a spec with two different MPI providers that fails; a
variant change that rebuilds exactly three packages); `stk-modules` (a
module hierarchy: core, compilers, MPI; he loads and swaps, and the
environment variables and the visible modules change; goal: a swap of
compiler that silently unloads the MPI built with it); `stk-target`
(binaries built for three CPU targets and three nodes of a cluster:
which runs where and with which instructions; goal: the most specific
target that runs on every partition).
Calculations: packages rebuilt after a change; modules visible after a
sequence of loads; install prefixes counted for a matrix of compilers
and MPIs.
Run here: nothing of Spack, EasyBuild or Lmod. Commands from their
named releases' documentation, not run; a spec's syntax checked against
Spack v1.2.2's documentation of specs.
Next: the stack in one file.

## 9. apptainer.rs · `schedulers.apptainer` · prefix `sif-` · "Containers on a cluster: Apptainer"

Cover: why Docker's daemon is not on a cluster: a root daemon, images
in layers on the node's disk, and a user who must not be root;
Apptainer 1.6's design, from its user guide: one SIF file (a
read-only SquashFS image with a header and optional signatures) that
sits on the shared file system like any file; the user stays himself
inside: same uid, home directory and `/tmp` bound by default (and the
options that change that, `--containall`, `--cleanenv`, `--bind`);
which namespaces it makes by default against Docker (mount, and the
others only on request: verify against 1.6's documentation); setuid
installation against unprivileged with user namespaces, and that
Ubuntu since 23.10 restricts unprivileged user namespaces with
AppArmor (this server refuses `unshare --user`: show the real error),
and what Apptainer 1.6's admin guide says to do about it; `--fakeroot`
for builds; building: a definition file (`Bootstrap: docker`, `From:`,
`%post`, `%environment`, `%runscript`), `apptainer build`, and pulling
an image from a registry and converting its layers to one SIF;
GPUs: `--nv` binds the host's driver libraries (and `--nvccli`), so
the driver stays the host's and the CUDA toolkit is the image's, with
the compatibility rule between them from NVIDIA's documentation; MPI
in a container: the hybrid model and the bind model (from the guide's
MPI chapter) and why the host's interconnect library matters (the tie
to "Parallel programming"); running under Slurm: `srun apptainer exec
image.sif …`, one container per task; persistent overlays for small
writes; Apptainer against Singularity (the project's history in two
sentences, from its documentation) and against Docker and Podman in a
table; the tie to the Linux build "A container runtime": he made the
namespaces himself; here a tool chooses fewer of them, on purpose.
Figures: `sif-layers` (a Docker image as stacked layers with their
files, and the SIF built from it as one flattened image: a file
deleted in a later layer, a file overwritten; he adds layers and
builds; goals: a file that exists in a layer but not in the SIF; the
size saved by flattening a deletion); `sif-ns` (the namespaces and
mounts of a process under Docker's defaults, Apptainer's defaults and
Apptainer with `--containall`, compared row by row: uid, home, `/tmp`,
network, PID; goal: the options that make Apptainer isolate the home
directory and the environment); `sif-gpu` (a host driver version and
an image's CUDA version he sets, with the compatibility rule of the
named NVIDIA documentation: runs, runs in compatibility mode, or fails;
goal: the oldest driver that runs a stated image).
Calculations: the SIF size from layers with deletions; whether an
image's CUDA runs on a driver; files a user can write inside a
container by default.
Run here: only the refused `unshare --user --map-root-user id` and the
value of `/proc/sys/kernel/apparmor_restrict_unprivileged_userns`, to
show the restriction; everything of Apptainer from the 1.6 guide, not
run.
Next: the lab, Slurm on his own laptops.

## Lab. lab.rs · `schedulers.lab` · "Slurm on your own laptops"

(Follow `brief-lab-data.md`.) Material: `learn/labs/schedulers/`
(configuration files with every value commented, a script that
generates the MUNGE key and copies it, small job scripts, and a
`README.md`). `map.rs` gives the course's project the title "A
cluster on your own laptops, and a backfill simulator", which names the
lab and the build together: the lab is titled "Slurm on your own
laptops", the build keeps the map's title.

This lab is unlike the earlier ones: nothing in it can be run on the
server, and the writer cannot run it either. It happens on his three
Linux laptops (the ThinkPad as the controller and a compute node, the
two Acers as compute nodes with one Nvidia GPU each) on one network.
So: every command is written from the Slurm 26.11 documentation
(`quickstart_admin.html`, `slurm.conf.html`, `cgroup.conf.html`,
`gres.html`, `accounting.html`, `slurmdbd.conf.html`, `munge`'s own
documentation and the distribution's), EVERY task is marked **NOT RUN**
in its text, and where the guide shows output the task describes in
words what he should see and what to do if he sees otherwise, never
an invented transcript. The first text step says plainly that his
first run is the test of this lab and asks him to note each step that
differs, to report it so the lab can be corrected. The writer's report
lists every command as not run. Questions follow the brief: reasons and
mechanism, never his numbers.

Prerequisites, stated in a task: root on all three laptops; one
distribution on all three (write for Debian/Ubuntu and give the
Fedora/RHEL lines where they differ; writer must verify package names
for the release he will meet); the same Slurm release everywhere:
distribution packages are often older than 26.11 (say so; check the
version in Ubuntu's archive and say which), so the lab builds 26.11
from the release tarball into packages as `quickstart_admin.html`
describes, with NVML available at build time on the Acers so that
`AutoDetect=nvml` works; synchronised clocks; names that resolve
(`/etc/hosts`); a firewall rule for the Slurm ports; and that it
changes his laptops' system configuration, with a final task that
removes it all.

Tasks, in order (each NOT RUN):
(1) plan on paper: the hosts, their cores, memory and GPU (from
`lscpu`, `free`, `nvidia-smi`), the node lines and one partition
`debug` and one `gpu`; predict what `slurmd -C` will print as a node
line before running it on each; (2) MUNGE: one key on all three,
`munge -n | ssh other unmunge` succeeds; then break it on purpose (a
different key, a clock moved by hours) and see the failure, predicted
first; (3) `slurm.conf` and `cgroup.conf` (cgroup v2, `ConstrainCores`,
`ConstrainRAMSpace`, `ConstrainDevices` on) and `gres.conf`
(`AutoDetect=nvml`) written, copied to every node or served configless;
(4) start `slurmctld` and `slurmd` with systemd; `sinfo` shows three
idle nodes; one does not register: read `slurmd`'s log and fix it;
(5) accounting: MariaDB, `slurmdbd`, `sacctmgr add cluster`, accounts
`mobility` and `vision` with shares, users; `sacct` after a job;
(6) jobs: `sbatch` a script, `srun` a step across three nodes,
`squeue`, `scontrol show job`; a job array; a dependency; (7)
cgroups: a job that allocates past its `--mem`: `OUT_OF_MEMORY` in
`sacct`, and the job's cgroup read under `/sys/fs/cgroup` while it
runs (find the path from `/proc/<pid>/cgroup`; the layout from
`cgroup_v2.html`); a job that starts more threads than cores and stays
inside its cpuset; (8) GPUs: `--gpus=1` on an Acer, `nvidia-smi`
inside the job sees one GPU and `CUDA_VISIBLE_DEVICES` is set; a job
without `--gpus` sees none (`ConstrainDevices`); two GPU jobs queue for
one GPU; optionally `gres/shard` and two jobs sharing it; (9)
priority and fair share: weights for age and fair share set, a burst of
jobs from `vision`, then `sprio` and `sshare` read and explained;
`PriorityDecayHalfLife` set short (minutes) to watch the decay within
the lab, with the warning that this is for the lab only; (10)
backfill: fill the cluster with long jobs, queue a wide job at the
head, submit a short narrow one, predict whether it starts, see it
start, and `squeue --start` for the head; repeat with a time limit too
long to fit; (11) failure: stop `slurmd` on one Acer while a job runs
there: the node goes `DOWN` after `SlurmdTimeout` (predict when), the
job's fate; then bring it back and `scontrol update nodename=…
state=resume`, with the reason `ReturnToService=0`; stop `slurmdbd` and
see jobs still run; (12) `sdiag`: backfill cycles and jobs tested;
(13) take it down: stop and disable every unit, remove packages,
keys and the database, as a checklist.

Fallback for one machine, in its own text step and tasks: several
`slurmd` on one host with `--enable-multiple-slurmd` at configure time
and `NodeName`s with their own `Port`, or three containers on one
laptop (writer picks one, from the 26.11 documentation, and says
which); what it cannot show: a real network partition and a node that
truly disappears, real cores split between nodes (the "nodes" share
one kernel and one cgroup tree), a GPU per node, clock skew between
machines, and timings of any kind.
Next: the build.

## Build. build.rs · "A cluster on your own laptops, and a backfill simulator"

(Follow `brief-build-data.md`.) Starter `learn/builds/backfill-sim/`,
reference `learn/builds/.reference/backfill-sim/`, build id `backfill`.
Standard library only, no `unsafe`, no threads needed. A discrete-event
simulator of a batch scheduler in the manner of Slurm's
`sched/backfill` with `priority/multifactor`, graded entirely by tests
on any machine with no cluster. About 600 to 1 500 lines for him
(aim for 1 200). Time is an integer of seconds; nothing reads a clock.
Every tie-break is documented and tested (equal priority: earlier
submit, then lower job id), so that decisions are exact and the tests
can assert them. The README says plainly where it is simpler than Slurm
(one scheduling pass per event and per `bf_interval` instead of two
independent loops; no topology; no preemption; no QOS) and that its
decisions are compared with Slurm's only by the learner on his own
cluster.

Milestones:
1. jobs, nodes and a trace: the types (job: id, user, account, submit
   time, partition, nodes, cores a node, memory, GPUs, time limit,
   actual run time); a reader of the Standard Workload Format (the 18
   fields of https://www.cs.huji.ac.il/labs/parallel/workload/swf.html,
   `;` header lines, `-1` for missing) with errors, never panics; a
   generator with its own small seeded PRNG (written in the starter as
   given code, tested) that makes a workload of stated size with
   run times shorter than limits by a stated distribution; the
   event queue and a first-come-first-served scheduler as the baseline;
2. resources and partitions: nodes with cores, memory and GPUs,
   shared nodes with cons_tres-like accounting or whole-node
   partitions; partitions with node sets, `MaxTime` and
   `DefaultTime`; a job ended at its time limit when its run time is
   longer (`TIMEOUT`); refusing a job no partition can ever hold;
3. the availability profile: a step function of free resources over
   future time, built from running jobs' ends AT THEIR TIME LIMITS;
   earliest start of a job in it; insert and remove; tested on
   hand-drawn charts, including the case of the lesson's figure
   `bf-chart`;
4. EASY backfill: a reservation for the first blocked job only; a lower
   job starts now if it fits and does not delay that reservation; a
   test that EASY may delay the second job in the queue (the classic
   example);
5. conservative backfill: a reservation for every job up to a queue
   depth (`bf_max_job_test`), recomputed when a job ends early, with a
   window (`bf_window`) and a resolution (`bf_resolution`) that round
   times as Slurm's documentation describes; a test that no job ever
   starts later than the reservation it was given; the `bf_interval`
   cadence as a setting;
6. multifactor priority: age (capped at `PriorityMaxAge`), fair share
   with usage decayed by a half-life every calc period, the classic
   factor 2^(−U/S) over a two-level account tree, job size and
   partition factors, weights as in `slurm.conf`; the queue re-ordered
   at each pass; tests with values computed by hand (state them in the
   test's comment); Fair Tree as an optional last part of the milestone,
   tested on the lesson's two groups;
7. advance reservations: a set of nodes held for a window and for named
   accounts, honoured by the profile, with jobs that would overlap the
   window held back; a maintenance reservation that drains the machine
   before it starts and the backfill that fills the drain;
8. metrics and a command line: per job wait, response, bounded slowdown
   (with a stated threshold, 10 s as in the literature: cite Feitelson),
   utilisation and makespan; `backfill-sim run --policy fcfs|easy|
   conservative --trace file.swf` printing a summary and, for the
   comparison, each job's planned start in the shape `squeue --start`
   prints (fields from the 26.11 `squeue` page).

The trace: the Parallel Workloads Archive's pages state no licence
(the archive page asks users to cite it and the logs page to name the
exact file; neither speaks of redistribution; checked for this outline
on 9 December 2026), so NO extract of a real log is shipped. Tests use
hand-written traces and the seeded generator. The README tells him how
to download one log himself (writer chooses a small cleaned log from
the archive's table, for example the KTH SP2 log of 28 476 jobs on 100
processors, Sep 1996 to Aug 1997, and verifies its site and size on the
archive's page) and to cite the archive as it asks.

Measures (he predicts first): mean wait and mean bounded slowdown under
FCFS, EASY and conservative on the generated workload of a stated seed
and size, and on the downloaded log; the same with time limits equal to
run times, as given, and doubled (the effect of honest limits);
utilisation at the three policies; the share of the machine the two
accounts get over a simulated month at two half-lives. Optional last
step, NOT RUN by the writer and marked so: the same small trace of
`sleep` jobs submitted to his lab cluster with matching weights and
`SchedulerParameters`, `sbatch --test-only` and `squeue --start`
compared with the simulator's planned starts, with the known reasons
they may differ listed in the README (independent main and backfill
loops, `bf_interval` phase, `bf_resolution` rounding, `bf_continue`,
job arrays). Keep the map's title for the build (`map.rs` and the
course's `mod.rs`, when it is made, use it): the optional last step is
where the cluster of the title meets the simulator.
