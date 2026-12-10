//! Lesson 5: Kubernetes: pods, the scheduler, the control loop.
//!
//! Its figures: a ReplicaSet controller you step, with a watch event you
//! can lose and a toy edge-triggered controller beside the source's
//! level-triggered one; five nodes that kube-scheduler filters and scores
//! for a pod you write; four pods on one node whose requests and limits
//! you set, with their QoS class, cgroup files, `oom_score_adj` and the
//! kubelet's eviction order; and two training jobs placed pod by pod or as
//! gangs.
//!
//! Kubernetes is pinned at 1.37 (1.37.4, released 8 December 2026). The
//! rules are from the source at tag `v1.37.4`:
//! `pkg/controller/replicaset/replica_set.go`, `pkg/controller/controller_utils.go`,
//! `cmd/kube-controller-manager/app/controllermanager.go`,
//! `pkg/scheduler/apis/config/v1/default_plugins.go` and `defaults.go`,
//! `pkg/scheduler/framework/plugins/noderesources/fit.go`,
//! `resource_allocation.go`, `least_allocated.go`, `most_allocated.go`,
//! `requested_to_capacity_ratio.go`, `balanced_allocation.go`,
//! `pkg/scheduler/framework/plugins/helper/shape_score.go`,
//! `normalize_score.go`, `spread.go`,
//! `pkg/scheduler/framework/plugins/tainttoleration/taint_toleration.go`,
//! `nodeaffinity/node_affinity.go`, `podtopologyspread/scoring.go`,
//! `queuesort/priority_sort.go`, `defaultbinder/default_binder.go`,
//! `pkg/scheduler/framework/types.go`, `pkg/scheduler/schedule_one.go`,
//! `pkg/scheduler/backend/queue/scheduling_queue.go` and `backoff_queue.go`,
//! `pkg/apis/core/v1/helper/qos/qos.go`, `pkg/apis/core/v1/defaults.go`,
//! `pkg/apis/batch/v1/defaults.go`, `pkg/controller/job/job_controller.go`,
//! `pkg/kubelet/qos/policy.go`, `pkg/kubelet/cm/helpers_linux.go`,
//! `cgroup_manager_linux.go`, `pkg/kubelet/eviction/helpers.go`,
//! `eviction_manager.go`, `defaults_linux.go`, `pkg/features/kube_features.go`.
//! The documentation of 1.37 read with them, on 9 December 2026: the pages
//! Kubernetes Components, Controllers, ReplicaSet, Job, Kubernetes
//! Scheduler, Scheduling Framework, Resource Bin Packing, Taints and
//! Tolerations, Pod Priority and Preemption, Pod Quality of Service
//! Classes, Node-pressure Eviction, Resource Management for Pods and
//! Containers and Gang Scheduling; the release post of 8 September 2026 on
//! workload-aware scheduling; `controllers.md` in `kubernetes/community`;
//! the quick starts of kind v0.33.0 and k3s. No cluster runs on the machine
//! this was written on; the figures run those rules as models.

use std::collections::BTreeMap;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![kubernetes()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "k8s-loop" => Box::new(Loop::new(spec)),
        "k8s-score" => Box::new(Score::new(spec)),
        "k8s-qos" => Box::new(Qos::new(spec)),
        "k8s-gang" => Box::new(Gang::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn kubernetes() -> Lesson {
    let task = [4000, 16 * GIB];
    let (c2_fit, c2_bal, c2_total) = node_score(Strategy::Least, 2, [0, 0], task);
    let (c1_fit, c1_bal, c1_total) = node_score(Strategy::Least, 1, [0, 0], task);
    let (_, _, c3_total) = node_score(Strategy::Least, 3, [0, 0], task);
    let (_, _, m3_first) = node_score(Strategy::Most, 3, [0, 0], task);
    let (_, _, m3_second) = node_score(Strategy::Most, 3, task, task);
    let (_, _, l1_second) = node_score(Strategy::Least, 1, [0, 0], task);
    let (_, _, l2_second) = node_score(Strategy::Least, 2, task, task);
    let q_fit = fit_score(
        Strategy::Least,
        [6000 + 2000, (20 + 8) * GIB],
        [16_000, 64 * GIB],
    );
    let slip_fit = fit_score(Strategy::Least, [6000, 20 * GIB], [16_000, 64 * GIB]);
    let no_node = Score::with_pod([12_500, 16 * GIB], 0).message();
    let edge = after_lost_delete(false);
    let level = after_lost_delete(true);
    let w4 = cpu_weight(cpu_shares(4000));
    let w1 = cpu_weight(cpu_shares(1000));
    let adj = burstable_oom(4 * GIB);
    let safe = least_safe_gpus(3, 4);
    let stuck = Sim::interleaved(6, 2, 4, false).run_out();
    Lesson::new(
        "schedulers",
        "kubernetes",
        "Kubernetes: pods, the scheduler, the control loop",
        35,
    )
    .summary("See Kubernetes as stored intent kept true by control loops: step a ReplicaSet controller that survives a lost event, score nodes as kube-scheduler 1.37 does, turn requests and limits into QoS classes, cgroup files and an eviction order, and watch pod-by-pod scheduling deadlock two training jobs that gang scheduling would not.")
    .text(
        r##"
*Slurm from the inside* ended at the other kind of scheduler. Slurm and Kubernetes start from the same problem, many programs on many machines, and choose opposite designs. Slurm runs a job **to an end**: a request waits in a queue, gets nodes, runs and is gone, and the controller's state is that queue. Kubernetes keeps a **declared state true for ever**: you store a description of what should exist, and programs called controllers work, without end, to make what exists match it. A batch job is one kind of declaration among many: "these pods should run until enough of them have succeeded".

The parts, in the words of the 1.37 documentation's page *Kubernetes Components*:

- **kube-apiserver**: "The core component server that exposes the Kubernetes HTTP API." Every other part is its client, and the others talk only through it (it calls the kubelets itself, for logs and `exec`).
- **etcd**: "Consistent and highly-available key value store for all API server data." What you asked for (each object's `spec`) and what was observed (its `status`) live here, and only the API server reads and writes it.
- **kube-scheduler**: "Looks for Pods not yet bound to a node, and assigns each Pod to a suitable node."
- **kube-controller-manager**: "Runs controllers to implement Kubernetes API behavior." The ReplicaSet controller, the Job controller and many more, in one process.
- **kubelet**, on every node: "Ensures that Pods are running, including their containers." It starts them through a container runtime and reports their status.

This lesson is pinned to Kubernetes 1.37 (1.37.4, released 8 December 2026). Every rule a figure models was read in the source at tag `v1.37.4`, and where the documentation says something else, the lesson says so and follows the source. No cluster runs on the machine this was written on: every command here is **not run**, and the figures run those rules as models.
"##,
    )
    .text(
        r##"
**Objects, spec and status.** Everything the API server stores is an object of some kind: a `Pod` (one or more containers that share a node: the unit that is placed and run), a `ReplicaSet` (keep *n* copies of a pod running), a `Deployment` (move a ReplicaSet to a new version), a `Job` (run pods until enough succeed), a `Node` (a machine, with its allocatable CPU and memory, its labels and its taints). Each has a `spec`, written by you, and a `status`, written by whatever does the work. A ReplicaSet for a server of the running example's fine-tuned model, in the `apps/v1` API:

```yaml
apiVersion: apps/v1
kind: ReplicaSet
metadata:
  name: model-api
spec:
  replicas: 3
  selector:
    matchLabels:
      app: model-api
  template:
    metadata:
      labels:
        app: model-api
    spec:
      containers:
      - name: server
        image: registry.example.eu/model-api:1.4
```

`kubectl apply -f model-api.yaml` (**not run**) stores it, and nothing runs yet. The ReplicaSet controller sees a ReplicaSet that wants 3 pods, finds none with the label `app: model-api`, and creates 3, named `model-api-` and five random characters. The scheduler sees 3 pods with no node and binds each to one. The kubelet on each of those nodes sees a pod bound to it and starts its container. Three controllers, each watching the API server and writing its own part, none calling another.

The guide to writing controllers (`controllers.md` in `kubernetes/community`) states the rule they all follow: "Level driven, not edge driven. Just like having a shell script that isn't running all the time, your controller may be off for an indeterminate amount of time before running again." And: "you can't count on having seen it turn from `false` to `true`, only that you now observe it being `true`." A controller acts on what **is**, never on the story of what changed.
"##,
    )
    .multi(
        "cmdown",
        "Your cluster's kube-controller-manager is stopped for an hour (it and any standby). Which of these still happen, during that hour or just after it? Tick all.",
        &[
            "The model-api pods already running keep running.",
            "A model-api pod you delete is replaced within seconds.",
            "A pod you create yourself, with no ReplicaSet, is bound to a node and started.",
            "kubectl get pods answers.",
            "A failed pod of a Job is replaced by a new one.",
            "When the controller manager is back, the pod you deleted is replaced, though nobody sends it the deletion again.",
        ],
        &[0, 2, 3, 5],
        "The first, third, fourth and last. Running pods are the kubelet's: it keeps them running whoever else is down. The scheduler and the kubelet are processes of their own, so a pod you create directly is still bound and started, and the API server answers `kubectl` from etcd.
\nThe ReplicaSet and Job controllers live inside kube-controller-manager, so during the hour nobody replaces a deleted pod or a failed one. And when it is back, nothing needs replaying: its informers fill their caches with every object afresh, every ReplicaSet is synced, the controller counts 2 pods where 3 are wanted and creates one. Compare *Slurm from the inside*: a stopped slurmctld held completions until it returned. Here nothing is held, because nothing needs to be: the state is in etcd, and the controller recomputes what to do from it.",
    )
    .hint("Which of these is done by a controller inside kube-controller-manager, and which by a process of its own?")
    .text(
        r##"
**Inside the ReplicaSet controller.** `pkg/controller/replicaset/replica_set.go` at `v1.37.4` is short enough to read, and it is the pattern of every controller:

1. **Informers** keep a local cache of ReplicaSets and Pods, filled by a list and kept current by a watch on the API server.
2. **Event handlers** (`addPod`, `updatePod`, `deletePod`, `addRS`, `updateRS`) do almost nothing: each finds the ReplicaSet concerned and puts its key, `namespace/name`, into a **work queue**. The queue holds a key once, however many events name it.
3. **Workers**, 5 by default (`ConcurrentRSSyncs`), take a key and run `syncReplicaSet`: read the ReplicaSet from the cache, list the pods its selector matches, and in `manageReplicas` take `diff`, the active pods minus `spec.replicas`. Too few: create them, in batches of 1, 2, 4 and so on (`slowStartBatch`), at most 500 in one sync (`BurstReplicas`). Too many: delete the surplus, chosen by a ranking: pods not yet on a node first, then Pending before Unknown before Running, not ready before ready, a lower `controller.kubernetes.io/pod-deletion-cost`, pods sharing a node with more of their siblings, then the more recently ready, the more restarted and the newer, by time in logarithmic buckets, ties broken by UID.
4. **Expectations**: after creating 2 pods it expects to see 2 pod events, and it does not manage replicas again until it has, or until 5 minutes pass (`ExpectationsTimeout` in `controller_utils.go`). Without that, a second sync before the cache caught up would create 2 more.
5. **Resync**: every 12 to 24 hours (`MinResyncPeriod` of 12 h, times a random factor between 1 and 2) the informer hands every cached ReplicaSet to `updateRS` again, which queues it; the source's comment: "a full informer resync can requeue any replica set".

Nothing in step 3 asks what changed. A lost notification costs time and no more: the informer's cache still holds the change, and the next event for that ReplicaSet, or the resync at the latest (which replays the cache, without asking the API server), makes the controller look again, and looking is enough. A watch that breaks is resumed or relisted, so the cache itself catches up.
"##,
    )
    .figure(
        fig("k8s-loop"),
        "The ReplicaSet controller as a model: `model-api` with `spec.replicas` 3. Press a pod to delete it, move **spec.replicas**, and press **Run the controller** for one turn of a worker. **Lose the next event** drops the next notification on its way from the informer to the controller's handlers; the change itself is stored all the same, and the informer's cache holds it. Press **Informer resync** for the resync of every 12 to 24 hours, which replays that cache. **Controller** switches between the source's level-triggered sync and a toy of mine that counts events instead: one pod more for each deletion it hears of, and the difference for each change of `spec.replicas` it hears of. The model sees its own creations at once (the source waits on its expectations, up to 5 minutes), creates in one batch, and deletes the newest pod first (the source ranks them as the text says).",
    )
    .goal(
        "repaired",
        "Lose an event, and let the level-triggered controller repair the damage anyway.",
        fig("k8s-loop"),
        "repaired=1",
        "Turn on **Lose the next event**, delete a pod, and run the controller: the queue is empty, so it does nothing, and 2 pods run where 3 are wanted. Nothing is stuck, only late. Any later event for `model-api` (delete another pod, change `spec.replicas`) or **Informer resync** puts the key back in the queue, and the sync that follows counts the pods there are against the pods wanted and makes up the whole difference, the lost deletion included.
\nThat is what level-triggering buys: being right does not depend on seeing every event, only on seeing the object again. Switch to the edge-triggered toy and do the same: it makes up only for what it heard, and a resync tells it nothing, because nothing in the ReplicaSet changed.",
    )
    .hint("Lose the event of a deletion. What puts model-api back in the queue?")
    .number(
        "edge",
        "Three model-api pods run and `spec.replicas` is 3. You delete one pod and its event is lost; then you set `spec.replicas` to 5, and that event arrives. How many pods exist after one turn of the edge-triggered toy?",
        edge as f64,
        "pods",
        &format!(
            "{edge}. The toy hears only \"replicas 3 → 5\" and adds the difference, 2, to the 2 pods that exist: {edge}. And it stays one short: every event it does hear moves the pods and the spec by the same amount, so the missing pod stays missing (until a scale to 0, when it cannot delete the pod that is not there).
\nThe level-triggered sync lists the pods, finds 2 where 5 are wanted, and creates 3: {level}. If you answered {level}, you answered for the source's controller, or added 2 to the 3 pods there were before the deletion; the toy never heard of the deletion, and only 2 pods were left to add to. Both controllers are in the figure."
        ),
    )
    .hint("The toy adds the difference between the old and the new spec.replicas to the pods that exist now.")
    .text(
        r##"
**The scheduler is one more controller.** It watches for pods whose `spec.nodeName` is empty (and whose `schedulerName` is `default-scheduler`), picks a node for each, and writes a `Binding` to the API server (`DefaultBinder`), which sets `nodeName`. That is all binding is: the kubelet on that node then sees a pod with its name on it.

Pods wait in a queue (`pkg/scheduler/backend/queue/`) of three parts:

- **activeQ**, ordered by the `PrioritySort` plugin: higher priority first, then the one queued earlier.
- **backoffQ**, for a pod that has just failed: it waits 1 s after its first failure, twice as long after each next one, at most 10 s (`podInitialBackoffSeconds` 1, `podMaxBackoffSeconds` 10).
- **Unschedulable pods**, for one that no node could take: a cluster event that might help (a node added, a pod deleted) moves it back, and after 5 minutes it goes back regardless.

One pod at a time leaves activeQ for a **scheduling cycle**, through the extension points of the *Scheduling Framework* page: PreFilter; **Filter** for each node ("If any filter plugin marks the node as infeasible, the remaining plugins will not be called for that node"); **PostFilter** if no node passed, where preemption lives; then PreScore, **Score**, NormalizeScore, Reserve and Permit. The **binding cycle** (PreBind, Bind, PostBind) then runs on its own, so the next pod's cycle need not wait for the API server.

The plugins on by default at `v1.37.4` (`default_plugins.go`), in order, with the weights of those that score: SchedulingGates, PrioritySort, NodeName, NodeUnschedulable, TaintToleration (3), NodeAffinity (2), NodePorts, NodeResourcesFit (1), VolumeRestrictions, NodeVolumeLimits, VolumeBinding, VolumeZone, PodTopologySpread (2), InterPodAffinity (2), DefaultPreemption, NodeResourcesBalancedAllocation (1), ImageLocality (1) and DefaultBinder, with DynamicResources (2) just before DefaultPreemption and NodeDeclaredFeatures at the end: both are always on in 1.37, because their feature gates are GA and locked. Neither scores a pod without resource claims. Enabling `GenericWorkload` adds GangScheduling.
"##,
    )
    .text(&format!(
        r##"
**How a node is filtered and scored.** For a pod with requests, the filters that matter here, in their order:

- **TaintToleration**: a node with a `NoSchedule` or `NoExecute` taint the pod does not tolerate fails with "node(s) had untolerated taint(s)". kubeadm taints control-plane nodes with `node-role.kubernetes.io/control-plane:NoSchedule`; administrators commonly taint GPU nodes too, here with `nvidia.com/gpu=present:NoSchedule`.
- **NodeAffinity**: a `nodeSelector` (or required affinity) that the node's labels do not meet: "node(s) didn't match Pod's node affinity/selector".
- **NodeResourcesFit**: each request against what is left, allocatable minus the requests of the pods already bound: "Insufficient cpu", "Insufficient memory", every shortfall listed. Requests, not use: an idle pod that asked for 8 CPUs holds 8.

When no node passes, the pod's message is `0/5 nodes are available:` and, for each reason, the number of nodes that gave it, sorted as text, then what preemption found (`FitError` in `framework/types.go`). Each node that passed is then scored from 0 to 100 by each plugin, times the plugin's weight:

- **NodeResourcesFit**, strategy `LeastAllocated` by default (cpu and memory, weight 1 each): for each resource `(allocatable − requested) × 100 / allocatable`, where requested includes the new pod, in whole numbers, and the average of the two, rounded down. A container without requests counts here as 100m of CPU and 200 MiB (`DefaultMilliCPURequest`, `DefaultMemoryRequest`); BalancedAllocation uses the real requests. `MostAllocated` takes `requested × 100 / allocatable` instead, and `RequestedToCapacityRatio` a shape you give; both are set in a `KubeSchedulerConfiguration`.
- **NodeResourcesBalancedAllocation**: how evenly the node's CPU and memory are requested, with the pod and without: each is `(1 − |f_cpu − f_mem| / 2) × 100`, rounded down, and the score `50 + (50 + with − without) / 2`. A pod that keeps the balance as it was gets 75.
- **TaintToleration** counts the `PreferNoSchedule` taints a node has that the pod does not tolerate; with none anywhere, every node gets 100, so 300 after the weight.
- The rest give nothing to choose by here: PodTopologySpread skips a pod with no constraints of its own, since the system's default spreading needs a Service, a ReplicaSet or the like selecting the pod, and a Job's pod has none; InterPodAffinity would also score the preferred terms of pods already running, and there are none, so it gives 0 everywhere; NodeAffinity has no preferences to score; and ImageLocality gives 0 for an image no node has yet.

So for a task of the nightly build, 4 CPU and 16 GiB, on `cpu-2` (16 CPU and 64 GiB, with 4 CPU and 16 GiB requested already): CPU `({c16} − {c8}) × 100 / {c16} = 50`, memory the same, so fit {c2_fit}; balance {c2_bal}; total {c2_fit} + {c2_bal} + 300 = {c2_total}. On `cpu-1` (6 CPU and 20 GiB requested) it is {c1_fit} + {c1_bal} + 300 = {c1_total}; on `cpu-3` (8 CPU, 32 GiB) {c3_total}. `cpu-2` wins. On a tie, the *Kubernetes Scheduler* page says "kube-scheduler selects one of these at random"; in the source at `v1.37.4` the scores go into a heap that is randomised only when scheduler extenders are configured, so without them a tie goes to whichever node the heap yields first, which depends on the order the parallel filter returned the nodes in: arbitrary, not deliberately random.
"##,
        c16 = grouped(16_000),
        c8 = grouped(8_000),
    ))
    .figure(
        fig("k8s-score"),
        "kube-scheduler's Filter and Score as a model, for a task of the nightly build (a Job's pod) on five nodes: `cp-1`, a control-plane node; `cpu-1` to `cpu-3`; and `gpu-1`, tainted for GPU work. Each node's bars show the CPU and memory already requested, and the pod's on the nodes that pass. Set the pod's requests, its **Rules** (a toleration of the GPU taint, a `nodeSelector` for zone `ams-a`, or both) and the **Scoring** strategy; `RequestedToCapacityRatio` scores cpu and memory with the shape of the *Resource Bin Packing* page, utilisation 0 → 0 and 100 → 10. A struck node shows the reason of the first plugin that failed it. **Schedule this pod** binds it where the scheduler would, and its requests then count. The total is NodeResourcesFit plus BalancedAllocation plus 300 from TaintToleration; on a tie the model takes the first node in its list, its own choice for a case the source leaves arbitrary.",
    )
    .number(
        "fit",
        "Work one out yourself: a pod of 2 CPU and 8 GiB, scored by `LeastAllocated` on `cpu-1` (16 CPU, 64 GiB, with 6 CPU and 20 GiB requested already). What does NodeResourcesFit give it?",
        q_fit as f64,
        "",
        &format!(
            "{q_fit}. CPU: with the pod, 6 + 2 = 8 of 16 are requested, and `({c16} − {c8}) × 100 / {c16} = 50`. Memory: 20 + 8 = 28 of 64 GiB, `(64 − 28) × 100 / 64 = 56.25`, which the source's whole numbers make 56. The average, `(50 + 56) / 2`, is {q_fit} in whole numbers.
\nIf you got {slip_fit}, you scored the node without the pod: the `requested` of the formula includes the pod being placed. Set the figure's pod to 2 CPU and 8 GiB to check: `cpu-1` shows fit {q_fit}.",
            c16 = grouped(16_000),
            c8 = grouped(8_000),
        ),
    )
    .hint("Add the pod's requests to what is requested already, then take (allocatable − requested) × 100 / allocatable for each resource.")
    .goal(
        "nonode",
        "Write a pod that no node passes, and read why.",
        fig("k8s-score"),
        "feasible=0",
        &format!(
            "Ask for more than any node has left. With no rules, `cp-1` and `gpu-1` fail on their taints, and `cpu-1`, `cpu-2` and `cpu-3` have 10, 12 and 8 CPUs left, so 12.5 CPUs fails on all three: `{no_node}` Each node is counted once, under the first plugin that failed it, which is why the tainted nodes are not also counted as short of CPU. More than 48 GiB of memory does it too, or a `nodeSelector` for `ams-a` with more than 10 CPUs.
\nThe pod then waits among the unschedulable pods until a cluster event might change the answer. Preemption could help only if pods of lower priority held those requests: in a real cluster the message goes on with what preemption found, which the model leaves out."
        ),
    )
    .hint("Free CPU is allocatable minus what is requested already. Which node has most left?")
    .goal(
        "packed",
        "Schedule two tasks of 4 CPU and 16 GiB with no rules, one after the other, onto the same node. Pick the strategy that does it.",
        fig("k8s-score"),
        "packed=1",
        &format!(
            "`MostAllocated`, or `RequestedToCapacityRatio` with the page's shape. From the start, `LeastAllocated` sends the first task to `cpu-2` ({c2_total}) and the second, now that `cpu-2` is fuller, to `cpu-1` ({l1_second} against {l2_second} for `cpu-2`): it spreads, which leaves room on every node and loses less when one fails. `MostAllocated` scores `cpu-3` highest both times ({m3_first}, then {m3_second}): the first task makes it fuller, which makes it score higher still. Packing keeps whole nodes free for a big pod, or lets an autoscaler remove an empty node.
\nNow tolerate the GPU taint under `LeastAllocated`: the large, little-used `gpu-1` wins both tasks. That is why GPU nodes are tainted: without the taint, the default strategy fills them with CPU work first."
        ),
    )
    .hint("You want a strategy that likes nodes that are already full.")
    .text(&format!(
        r##"
**Requests, limits and the cgroups of *Resources*.** A container's `resources.requests` are what the scheduler adds up against a node's allocatable; its `resources.limits` are what the kernel enforces. The kubelet makes a cgroup for each pod (with the systemd driver, a Burstable pod's is `/kubepods.slice/kubepods-burstable.slice/kubepods-burstable-pod<uid>.slice`, the example in `cgroup_manager_linux.go`) and writes into it, by `ResourceConfigForPod` in `pkg/kubelet/cm/helpers_linux.go`:

- **CPU request → weight.** `shares = milliCPU × 1024 / 1000` (at least 2), and on cgroup v2 `cpu.weight = 1 + (shares − 2) × 9999 / 262142`. A request of 4 CPU is 4096 shares, `cpu.weight` {w4}; 1 CPU gives {w1}. A weight is a share under contention, not a cap. That is the pod's cgroup. Each container's cgroup below it is written by the container runtime, and the library Kubernetes 1.37.4 pins for this, `opencontainers/cgroups` v0.0.7, converts shares with a curved formula instead (`ConvertCPUSharesToCgroupV2Value`): 1024 shares give 100 and 4096 give 303, so a 1-CPU container may read 100 there.
- **CPU limit → cap.** `cpu.max` of `milliCPU × 100` µs in every {p} µs: a limit of 4 CPU writes `400000 100000`. No limit, no cap.
- **Memory limit → `memory.max`.** The hard limit of *Resources*, with the OOM killer behind it. A memory request writes no limit; it counts for scheduling and for eviction. (MemoryQoS, Beta and on by default in 1.37, can also set `memory.high`; the documentation says the default kubelet configuration does not.)

From the same numbers each pod gets a **QoS class** (`ComputePodQOS` in `pkg/apis/core/v1/helper/qos/qos.go`, over CPU and memory in every container):

- **Guaranteed**: every container has CPU and memory limits, and requests equal to them.
- **BestEffort**: no container has any request or limit.
- **Burstable**: everything else.

One defaulting rule changes answers: "If limits are specified, but requests are not, default requests to limits" (`pkg/apis/core/v1/defaults.go`). The class picks the pod's cgroup parent and its containers' `oom_score_adj` (`pkg/kubelet/qos/policy.go`): Guaranteed −997, BestEffort 1000, Burstable `1000 − 1000 × memory request / memory capacity` in whole numbers, at least 3 and at most 999. A notebook requesting 4 GiB on a node of 64 GiB: `1000 − 62 = {adj}`. The *Node-pressure Eviction* page writes the lower bound as `max(2, …)`; the source's is 3.
"##,
        p = grouped(100_000),
    ))
    .text(
        r##"
**When the node runs short.** The kubelet checks its eviction signals every 10 s (`housekeeping-interval`); `memory.available` is the node's capacity minus its working set. The hard thresholds by default (`pkg/kubelet/eviction/defaults_linux.go`): `memory.available<100Mi`, `nodefs.available<10%`, `nodefs.inodesFree<5%`, `imagefs.available<15%`, `imagefs.inodesFree<5%`. When one is crossed it evicts pods, "at most a single pod during each eviction interval" (`eviction_manager.go`), until the signal is back above the threshold.

Which pod? For memory, `rankMemoryPressure` in `helpers.go` sorts by three keys in turn:

1. Pods whose memory use exceeds their memory request come first. No request counts as 0, so a BestEffort pod that uses any memory exceeds it.
2. Then the lower priority.
3. Then the larger use above the request.

The *Node-pressure Eviction* page states the same, and adds: "The kubelet does not use the pod's QoS class to determine the eviction order." The page on QoS classes simplifies: "Kubernetes will first evict BestEffort Pods running on that Node, followed by Burstable and finally Guaranteed Pods". Priority can overturn that order, and the source follows priority. Eviction is the kubelet's choice; if memory runs out faster than it looks, the kernel's OOM killer acts first, in a cgroup that reaches its `memory.max` or on the whole machine, steered by `oom_score_adj`.
"##,
    )
    .figure(
        fig("k8s-qos"),
        "One node of the model, `cpu-2` with 64 GiB, and four pods with fixed use: `build-0`, a task of the nightly build; `notebook`; `serving`, a model server whose PriorityClass gives it priority 1000; and `prep`, preparing data for the sweep. Pick a pod (or press it) and give it no resources, requests only, limits only, requests below limits, or requests equal to limits; each pod's numbers are fixed, and its limits stay above its use. Each row shows the QoS class, `oom_score_adj` and the pod cgroup's files as the `v1.37.4` source computes them. **Memory used outside the pods** stands for the rest of the node's working set; when `memory.available` falls under 100Mi, the kubelet evicts by `rankMemoryPressure`, one pod per round, until it is above.",
    )
    .goal(
        "limitsonly",
        "Make the notebook Guaranteed without writing a single request.",
        fig("k8s-qos"),
        "notebook=Guaranteed&nbrequests=0",
        "Pick the notebook and **limits only**. Its spec then has limits of 4 CPU and 8 GiB and no requests; defaulting copies the limits into the requests, so requests equal limits and the pod is Guaranteed: `oom_score_adj` −997, `cpu.max` `400000 100000`, `memory.max` 8 GiB. The catch: the scheduler now reserves 4 CPU and 8 GiB for a notebook that mostly waits for you to type. **requests = limits** gives the same class, written out; requests only, or requests below limits, give Burstable.",
    )
    .hint("Read the defaulting rule above: what happens to requests that are not written?")
    .order(
        "evictorder",
        "As the figure starts, rank the four pods in the order the kubelet would evict them, if memory stayed short after each eviction. Predict first; then raise Memory used outside the pods to check.",
        &[
            "prep (BestEffort, priority 0, uses 10 GiB)",
            "notebook (Burstable, priority 0, uses 6 GiB of a 4 GiB request)",
            "serving (BestEffort, priority 1000, uses 8 GiB)",
            "build-0 (Guaranteed, priority 0, uses 12 GiB of a 16 GiB request)",
        ],
        "prep, notebook, serving, build-0. Three pods use more than they requested: prep (10 GiB above a request of 0), notebook (2 GiB above 4 GiB) and serving (8 GiB above 0). build-0 uses 12 of its 16 GiB, so it goes last. Among the three, priority comes before size: prep and notebook have priority 0, serving has 1000, so serving waits; of the two, prep is further above its request.
\nOrdering by QoS class, BestEffort then Burstable then Guaranteed, puts serving before notebook. That is the QoS page's simplification; the source does not do it. With the slider at its top, 60 GiB, all four go in this order; at 32 GiB only prep goes.",
    )
    .with(fig("k8s-qos"))
    .hint("First split the pods by whether they use more than they requested. Then priority, then how far above.")
    .text(
        r##"
**Priority, preemption and the Job.** A `PriorityClass` gives a name a number, up to 1 000 000 000 for your own (the built-in `system-cluster-critical` is 2 000 000 000 and `system-node-critical` 2 000 001 000); a pod names one in `priorityClassName`, and without one gets 0, or the class marked `globalDefault`. Priority orders activeQ, and it lets a pod that fits nowhere **preempt**: PostFilter's DefaultPreemption looks for a node where evicting pods of lower priority makes room, sets the pod's `status.nominatedNodeName`, and the victims get their graceful termination period. `preemptionPolicy: Never` keeps the place in the queue without the evicting.

A `Job` (`batch/v1`) runs pods until enough succeed: `completions` of them in all, `parallelism` at a time, both 1 by default. With `completionMode: Indexed` each pod gets an index from 0, in the environment variable `JOB_COMPLETION_INDEX`. A failed pod is replaced after a back-off of "10s, 20s, 40s ... capped at ten minutes", until `backoffLimit`, 6 by default, is used up. For an array of tasks, `backoffLimitPerIndex` retries each index on its own (with `maxFailedIndexes` to give up early), while `backoffLimit` counts every failure in the Job. The nightly feature build as a Job, with requests equal to limits:

```yaml
apiVersion: batch/v1
kind: Job
metadata:
  name: features-2026-12-09
spec:
  completionMode: Indexed
  completions: 365
  parallelism: 12
  backoffLimitPerIndex: 2
  maxFailedIndexes: 10
  template:
    spec:
      restartPolicy: Never
      containers:
      - name: build
        image: registry.example.eu/features:3.2
        args: ["--day-index", "$(JOB_COMPLETION_INDEX)"]
        resources:
          requests: {cpu: "4", memory: 16Gi}
          limits: {cpu: "4", memory: 16Gi}
```

The sweep has the same shape, with `completions: 24` and a GPU in each pod's limits (the next lesson's subject); the notebook is one pod, or a Deployment of one replica. The weekly fine-tune, 4 GPUs as 4 workers that must all run at once, is where the default scheduler stops being enough.
"##,
    )
    .text(
        r##"
**What the default scheduler does not do.** It places one pod per cycle, now or not at all. It keeps no queue of jobs with quotas, no fair share between groups, no reservation of a node for a later start, and so no backfill: everything *Priority, fair share and backfill* built up in Slurm. And it does not know that four pods belong together. A distributed training job whose workers wait for each other at the start can be partly placed, its placed pods holding GPUs and doing nothing, and two such jobs can each hold part of the cluster and wait for ever. (On a real cluster the stuck workers usually time out and fail, and are retried, which repeats the deadlock rather than ending it: that is general practice, not a rule of the source.)

Kubernetes 1.37 has the start of an answer, all of it off by default. From the documentation and `pkg/features/kube_features.go`:

- **Gang scheduling**: Beta in 1.37, disabled by default, gate `GenericWorkload` "for all relevant components" (the release post names kube-apiserver, kube-controller-manager and kube-scheduler), and the page also requires the `scheduling.k8s.io/v1beta1` API group to be enabled, which a beta API is not by default (`--runtime-config` on kube-apiserver). The `Workload` and `PodGroup` APIs are in that group, and a PodGroup with a gang policy has a `minCount`. "The scheduler holds Pods in the PreEnqueue phase until" the PodGroup exists and has at least `minCount` pods; the group then gets one scheduling cycle, and "If it cannot find enough placements to satisfy the minCount requirement, none of the Pods are scheduled." A group's longest back-off is 10 s times the square root of its size (`backoff_queue.go`).
- **A gang policy on a Job**: Alpha since 1.36, gate `WorkloadWithJob`, which `kube_features.go` makes depend on `GenericWorkload`. The Job controller turns `.spec.scheduling` into the Workload and PodGroup; an omitted `minCount` "defaults to the Job's .spec.parallelism". From the Job page:

```yaml
  scheduling:
    schedulingPolicy:
      gang: {}
```

- **Topology-aware workload scheduling** (`TopologyAwareWorkloadScheduling`, Alpha since 1.36), **composite pod groups** (`CompositePodGroup`, Alpha in 1.37), **a PodGroup's preemption policy** (`PodGroupPreemptionPolicy`, Alpha in 1.37) and **DRA claims for a whole workload** (`DRAWorkloadResourceClaims`, Beta in 1.37, off by default).

On a stock 1.37 cluster none of this is on; *Batch on Kubernetes: Kueue and Volcano* takes up the add-ons that sites run instead.
"##,
    )
    .figure(
        fig("k8s-gang"),
        "Two training jobs, A and B, each of 4 worker pods with 1 GPU, that train only when all 4 run. 6 GPUs are free: 4 on `gpu-1` and 2 on `gpu-2`, whose other 2 hold sweep trials. Each **Next step** creates one pod, in the order **Arrival** picks, runs the scheduler, and lets a job that has all its workers train; a job trains for 3 steps and then frees its GPUs. **Scheduler** is the default, one pod at a time, or gang scheduling with a PodGroup of `minCount` 4 for each job, as the *Gang Scheduling* page describes it. The model retries every waiting pod at every step, where the scheduler would wait for a cluster event or a back-off, and it leaves out which node a gang lands on.",
    )
    .goal(
        "deadlock",
        "Deadlock the two jobs.",
        fig("k8s-gang"),
        "deadlock=1",
        &format!(
            "The default scheduler, with interleaved arrival. A0, B0, A1, B1, A2 and B2 each find a free GPU, and after 6 steps all 6 are held, each job with 3 of its 4 workers. A3 and B3 find no GPU and wait as unschedulable; the {stuck} placed workers wait for their missing peers; in the model nothing will ever free a GPU. (On a real cluster the stuck workers usually time out and fail, and are retried, which repeats the deadlock rather than ending it: general practice, not the source.) The scheduler broke none of its own rules, pod by pod, and nothing preempts, since all the pods have the same priority.
\nArriving one job after the other, the same scheduler gives A its 4, and B's first 2 hold GPUs idle only until A finishes. Under gang scheduling A's group is placed whole once its 4th pod exists, and B's waits whole: no GPU is ever held by a job that cannot train."
        ),
    )
    .hint("Let both jobs' pods arrive turn about, under the scheduler that places one pod at a time.")
    .number(
        "gpus",
        "Three such jobs, each of 4 one-GPU workers, arrive interleaved under the default scheduler. What is the fewest free GPUs with which they cannot deadlock?",
        safe as f64,
        "GPUs",
        &format!(
            "{safe}. A deadlock needs every unfinished job short of its 4 with no GPU free, and a job that is short holds at most 3. So three stuck jobs hold at most 3 × 3 = 9 GPUs: with 9, the interleaved order fills exactly that, 3 each, 9 pods placed and none training. With {safe}, whatever the order, the 10th GPU must complete one job, which trains, finishes and frees its 4, and the rest follow.
\nIf you said 12, you gave every job room at once, which is more than needed; 4 is enough only under gang scheduling, which never places part of a group."
        ),
    )
    .hint("How many GPUs can three jobs hold while every one of them is still one worker short?")
    .text(
        r##"
**Slurm and Kubernetes, side by side.**

1. **What you hand over.** Slurm: a job script, to a queue. Kubernetes: an object, to the API server, kept in etcd.
2. **What is placed.** Slurm: a job's whole allocation at once. Kubernetes: one pod per cycle, a group only with gang scheduling.
3. **Order of waiting work.** Slurm: multifactor priority, with fair share where the site weights it. kube-scheduler: a PriorityClass's number, then the time the pod was last added to the queue, and no fair share.
4. **Filling gaps.** Slurm backfills, planning with time limits. Kubernetes has deadlines (`activeDeadlineSeconds`) that end a pod or a Job, but the scheduler never plans with them, and there is no backfill.
5. **The future.** Slurm's backfill reserves nodes for the expected start of every job it tests and cannot start now (conservative by default; `bf_job_part_count_reserve=1` makes it EASY). The default scheduler places now or not at all.
6. **Asking for resources.** Slurm: `--cpus-per-task`, `--mem`, `--gres`. Kubernetes: requests and limits for each container.
7. **Enforcing them.** Both through cgroup v2. Slurm, with `ConstrainRAMSpace=yes` in `cgroup.conf`, writes the job's memory request into `memory.max`; Kubernetes writes the limit there, and a request only reserves.
8. **Running short of memory.** Slurm: the OOM killer in the job's cgroup. Kubernetes: the kubelet's eviction ranking first, then the OOM killer, steered by `oom_score_adj`.
9. **When something dies.** Slurm requeues by its rules (`JobRequeue`) or ends the job. Kubernetes' controllers see a difference from the spec and make up for it, for as long as the object exists.
10. **Records.** Slurm keeps accounting in slurmdbd, for `sacct` and for fair share. Kubernetes keeps objects until they are deleted, and no usage history of its own.

Nothing in this lesson needs a cluster, and none is installed on your machines. To try one later on a laptop, the documentation of each offers: **kind** v0.33.0, which runs a cluster in containers, with node image `kindest/node:v1.37.0` by default, using Docker, Podman or nerdctl, started with `kind create cluster`; or **k3s** v1.37.3+k3s1, installed as a service by `curl -sfL https://get.k3s.io | sh -`, which writes its kubeconfig to `/etc/rancher/k3s/k3s.yaml` and, on a single server, keeps its state in an embedded SQLite database rather than etcd. Both **not run**.
"##,
    )
    .text(
        "**What you can do now**

- Say how Kubernetes' design differs from Slurm's: stored intent kept true by control loops, against a queue of jobs run to an end.
- Name the control plane's parts and what each owns, and say what still works while kube-controller-manager is down.
- Explain level-triggered reconciliation, and why a lost event costs a ReplicaSet time and not pods.
- Follow a pod from `kubectl apply` through the ReplicaSet controller, the scheduler's queue and cycle, binding and the kubelet.
- Compute a node's NodeResourcesFit and BalancedAllocation scores, and read a `0/5 nodes are available` message.
- Choose a scoring strategy to spread or to pack, and say why GPU nodes are tainted.
- Give a pod the QoS class you mean, and say which cgroup files and `oom_score_adj` follow from it.
- Predict the kubelet's eviction order under memory pressure.
- Write a Job for an array of tasks, and say why a distributed training job needs gang scheduling and what 1.37 offers for it.

Next: GPUs, which Kubernetes did not know about.",
    )
}

// What the figures share.

const GIB: i64 = 1024;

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

/// `text` in lines of at most `width` characters, broken at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// MiB as GiB: "16 GiB", "12.5 GiB".
fn gib(mib: i64) -> String {
    if mib % GIB == 0 {
        format!("{} GiB", mib / GIB)
    } else {
        format!("{:.1} GiB", mib as f64 / GIB as f64)
    }
}

/// Millicores as CPUs: "4", "0.5".
fn cpus(milli: i64) -> String {
    if milli % 1000 == 0 {
        format!("{}", milli / 1000)
    } else {
        format!("{:.1}", milli as f64 / 1000.0)
    }
}

fn nth(n: usize) -> &'static str {
    match n {
        1 => "1st",
        2 => "2nd",
        3 => "3rd",
        _ => "4th",
    }
}

// The ReplicaSet controller.

const RS_NAME: &str = "model-api";
const LETTERS: &[u8] = b"bcdfghjklmnpqrstvwxz2456789";

/// The five characters after `model-api-` of the pod numbered `id`.
fn suffix(id: u32) -> String {
    let mut x = id.wrapping_mul(2_654_435_761).wrapping_add(97_531);
    let mut out = String::new();
    for _ in 0..5 {
        out.push(char::from(LETTERS[(x % 27) as usize]));
        x /= 27;
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Deleted,
    Scaled(u32, u32),
    Resync,
}

/// A ReplicaSet, its pods, and a controller that is level-triggered (as
/// the source) or a toy that counts events.
#[derive(Clone, Debug)]
pub struct Loop {
    level: bool,
    desired: u32,
    pods: Vec<u32>,
    next: u32,
    queued: bool,
    events: Vec<Event>,
    drop: bool,
    lost: u32,
    repaired: bool,
    said: Vec<String>,
}

impl Loop {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self::start(true)
    }

    fn start(level: bool) -> Self {
        Self {
            level,
            desired: 3,
            pods: vec![0, 1, 2],
            next: 3,
            queued: false,
            events: Vec::new(),
            drop: false,
            lost: 0,
            repaired: false,
            said: vec![format!(
                "The {} controller has made 3 pods for spec.replicas 3, and nothing waits.",
                if level {
                    "level-triggered"
                } else {
                    "edge-triggered"
                }
            )],
        }
    }

    fn name(id: u32) -> String {
        format!("{RS_NAME}-{}", suffix(id))
    }

    /// An event on its way to the controller, unless it is lost.
    fn notify(&mut self, event: Event) {
        if self.drop {
            self.drop = false;
            self.lost += 1;
            self.said
                .push("The watch lost that event: the controller never hears of it.".to_owned());
            return;
        }
        if self.level {
            self.queued = true;
        } else {
            self.events.push(event);
        }
    }

    fn kill(&mut self, id: u32) {
        if let Some(at) = self.pods.iter().position(|p| *p == id) {
            self.pods.remove(at);
            self.said.push(format!("You deleted {}.", Self::name(id)));
            self.notify(Event::Deleted);
        }
    }

    fn scale(&mut self, to: u32) {
        if to != self.desired {
            let from = self.desired;
            self.desired = to;
            self.said
                .push(format!("You set spec.replicas from {from} to {to}."));
            self.notify(Event::Scaled(from, to));
        }
    }

    fn resync(&mut self) {
        self.said.push(
            "The informer resynced: every cached ReplicaSet goes to the update handler.".to_owned(),
        );
        if self.level {
            self.queued = true;
        } else {
            self.events.push(Event::Resync);
        }
    }

    fn create(&mut self, n: u32) {
        for _ in 0..n {
            self.pods.push(self.next);
            self.next += 1;
        }
    }

    /// Deletes the newest `n` pods (or all there are).
    fn delete(&mut self, n: u32) -> u32 {
        let mut done = 0;
        while done < n && self.pods.pop().is_some() {
            done += 1;
        }
        done
    }

    /// One turn of the controller.
    fn run(&mut self) {
        let before = self.pods.len();
        if self.level {
            if !self.queued {
                self.said
                    .push("The work queue is empty: the controller waits.".to_owned());
                return;
            }
            self.queued = false;
            let have = self.pods.len() as u32;
            let line = if have < self.desired {
                self.create(self.desired - have);
                format!(
                    "Sync: {have} pods for spec.replicas {}, so it creates {}.",
                    self.desired,
                    self.desired - have
                )
            } else if have > self.desired {
                self.delete(have - self.desired);
                format!(
                    "Sync: {have} pods for spec.replicas {}, so it deletes {}.",
                    self.desired,
                    have - self.desired
                )
            } else {
                format!(
                    "Sync: {have} pods for spec.replicas {}: nothing to do.",
                    self.desired
                )
            };
            self.said.push(line);
        } else {
            if self.events.is_empty() {
                self.said
                    .push("No event waits: the counting toy does nothing.".to_owned());
                return;
            }
            let events = std::mem::take(&mut self.events);
            for event in events {
                let line = match event {
                    Event::Deleted => {
                        self.create(1);
                        "Toy: it heard of a deletion, so it creates 1 pod.".to_owned()
                    }
                    Event::Scaled(from, to) if to > from => {
                        self.create(to - from);
                        format!("Toy: replicas {from} → {to}, so it creates {}.", to - from)
                    }
                    Event::Scaled(from, to) => {
                        let done = self.delete(from - to);
                        format!("Toy: replicas {from} → {to}, so it deletes {done}.")
                    }
                    Event::Resync => {
                        "Toy: a resync, but the spec did not change, so it does nothing.".to_owned()
                    }
                };
                self.said.push(line);
            }
        }
        if self.level
            && self.lost > 0
            && self.pods.len() != before
            && self.pods.len() == self.desired as usize
        {
            self.repaired = true;
        }
    }
}

impl Figure for Loop {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (4.0, 12.0),
            "lf-small lf-muted",
            "ReplicaSet model-api, as a model",
        );
        svg.rect((4.0, 20.0, 170.0, 58.0), 4.0, "lf-c1");
        svg.text((12.0, 36.0), "lf-small lf-bold", "API server and etcd");
        svg.text(
            (12.0, 52.0),
            "lf-small lf-mono",
            &format!("spec.replicas: {}", self.desired),
        );
        svg.text(
            (12.0, 68.0),
            "lf-small",
            &format!(
                "{} with app=model-api",
                counted(self.pods.len(), "pod", "pods")
            ),
        );
        svg.rect((226.0, 20.0, 170.0, 58.0), 4.0, "lf-c2");
        svg.text((234.0, 36.0), "lf-small lf-bold", "ReplicaSet controller");
        svg.text(
            (234.0, 52.0),
            "lf-small",
            if self.level {
                "level-triggered"
            } else {
                "edge-triggered toy"
            },
        );
        let queue = if self.level {
            if self.queued {
                "queue: model-api".to_owned()
            } else {
                "queue: empty".to_owned()
            }
        } else {
            format!("events waiting: {}", self.events.len())
        };
        svg.text((234.0, 68.0), "lf-small lf-mono", &queue);
        svg.arrow(
            (176.0, 49.0),
            (224.0, 49.0),
            if self.drop {
                "lf-bad-line lf-dash"
            } else {
                "lf-line"
            },
        );
        svg.text((200.0, 43.0), "lf-mid lf-tiny lf-muted", "watch");
        if self.drop {
            svg.text((200.0, 64.0), "lf-mid lf-tiny lf-bad", "will lose");
        }
        svg.text(
            (4.0, 98.0),
            "lf-small lf-muted",
            "Pods (press one to delete it)",
        );
        if self.pods.is_empty() {
            svg.text((4.0, 128.0), "lf-small", "No pods.");
        }
        for (k, &id) in self.pods.iter().take(12).enumerate() {
            let x = 4.0 + 66.0 * (k % 6) as f64;
            let y = 106.0 + 54.0 * (k / 6) as f64;
            let tail = suffix(id);
            svg.hit(
                &format!("pod-{id}"),
                &format!("Delete {}", Self::name(id)),
                |s| {
                    s.rect((x, y, 60.0, 46.0), 4.0, "lf-bit");
                    s.text((x + 30.0, y + 19.0), "lf-mid lf-tiny", "model-api-");
                    s.text((x + 30.0, y + 34.0), "lf-mid lf-small lf-mono", &tail);
                },
            );
        }
        svg.hit("resync", "Informer resync", |s| {
            s.rect((4.0, 220.0, 220.0, 22.0), 4.0, "lf-bit");
            s.text(
                (114.0, 235.0),
                "lf-mid lf-small",
                "Informer resync (every 12 to 24 h)",
            );
        });
        if self.pods.len() > 12 {
            svg.text(
                (232.0, 235.0),
                "lf-small lf-muted",
                &format!("and {} more", self.pods.len() - 12),
            );
        }
        svg.text(
            (4.0, 262.0),
            "lf-small lf-muted",
            "What happened, latest last",
        );
        let mut lines: Vec<String> = Vec::new();
        for said in &self.said {
            lines.extend(wrap(said, 64));
        }
        let skip = lines.len().saturating_sub(5);
        for (k, line) in lines.iter().skip(skip).enumerate() {
            svg.text((4.0, 278.0 + 14.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("drop", "Lose the next event", self.drop),
            slider(
                "replicas",
                "spec.replicas",
                (0.0, 6.0, 1.0),
                f64::from(self.desired),
                format!("{}", self.desired),
            ),
            pick(
                "mode",
                "Controller",
                &["level-triggered (the source's)", "edge-triggered (a toy)"],
                usize::from(!self.level),
            ),
            button("step", "Run the controller", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("replicas") {
            self.scale(stop(v, 0, 6));
        }
        if let Some(i) = action.picked("mode") {
            let level = i == 0;
            if level != self.level {
                *self = Self::start(level);
            }
        }
        if let Some(id) = action.hit("pod-").and_then(|s| s.parse::<u32>().ok()) {
            self.kill(id);
        }
        if action.hit("resync").is_some() {
            self.resync();
        }
        match action.pressed() {
            Some("drop") => self.drop = !self.drop,
            Some("step") => self.run(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let queue = if self.level {
            if self.queued {
                "model-api waits in the work queue"
            } else {
                "the work queue is empty"
            }
        } else if self.events.is_empty() {
            "no event waits"
        } else {
            "events wait for the toy"
        };
        let lost = match (self.lost, self.repaired) {
            (0, _) => "no event has been lost".to_owned(),
            (n, true) => format!(
                "{} lost and a later sync made up for it",
                counted(n as usize, "event was", "events were")
            ),
            (n, false) => format!("{} lost", counted(n as usize, "event was", "events were")),
        };
        format!(
            "{} exist for spec.replicas {}; {queue}; {lost}.",
            counted(self.pods.len(), "model-api pod", "model-api pods"),
            self.desired
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "repaired" => flag(want, self.repaired),
            "pods" => is(want, self.pods.len() as f64),
            _ => false,
        })
    }
}

/// Pods after: 3 running, one deleted with its event lost, then
/// `spec.replicas` set to 5 and one turn of the controller.
fn after_lost_delete(level: bool) -> usize {
    let mut f = Loop::start(level);
    f.act(&Action::Press("drop".to_owned()));
    f.kill(0);
    f.scale(5);
    f.run();
    f.pods.len()
}

// kube-scheduler's Filter and Score.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Taint {
    None,
    ControlPlane,
    Gpu,
}

/// A node: allocatable millicores and MiB, and what is requested already.
#[derive(Clone, Copy, Debug)]
struct Node {
    name: &'static str,
    alloc: [i64; 2],
    requested: [i64; 2],
    taint: Taint,
    zone: &'static str,
}

const NODES: [Node; 5] = [
    Node {
        name: "cp-1",
        alloc: [4000, 16 * GIB],
        requested: [1000, 2 * GIB],
        taint: Taint::ControlPlane,
        zone: "ams-a",
    },
    Node {
        name: "cpu-1",
        alloc: [16_000, 64 * GIB],
        requested: [6000, 20 * GIB],
        taint: Taint::None,
        zone: "ams-a",
    },
    Node {
        name: "cpu-2",
        alloc: [16_000, 64 * GIB],
        requested: [4000, 16 * GIB],
        taint: Taint::None,
        zone: "ams-b",
    },
    Node {
        name: "cpu-3",
        alloc: [16_000, 64 * GIB],
        requested: [8000, 32 * GIB],
        taint: Taint::None,
        zone: "ams-b",
    },
    Node {
        name: "gpu-1",
        alloc: [32_000, 256 * GIB],
        requested: [8000, 64 * GIB],
        taint: Taint::Gpu,
        zone: "ams-b",
    },
];

const TAINT_REASON: &str = "node(s) had untolerated taint(s)";
const AFFINITY_REASON: &str = "node(s) didn't match Pod's node affinity/selector";

const RULES: [&str; 4] = [
    "none",
    "tolerate the GPU taint",
    "nodeSelector: zone ams-a",
    "both",
];
const RULES_SAID: [&str; 4] = [
    "no rules",
    "a GPU toleration",
    "a nodeSelector for ams-a",
    "a toleration and a nodeSelector",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Strategy {
    Least,
    Most,
    Ratio,
}

const STRATEGIES: [Strategy; 3] = [Strategy::Least, Strategy::Most, Strategy::Ratio];
const STRATEGY_NAMES: [&str; 3] = [
    "LeastAllocated",
    "MostAllocated",
    "RequestedToCapacityRatio",
];

/// `least_allocated.go`: free share of a resource, 0 if over.
fn least_allocated(requested: i64, capacity: i64) -> i64 {
    if capacity == 0 || requested > capacity {
        return 0;
    }
    (capacity - requested) * 100 / capacity
}

/// `most_allocated.go`: used share, the request capped at capacity.
fn most_allocated(requested: i64, capacity: i64) -> i64 {
    if capacity == 0 {
        return 0;
    }
    requested.min(capacity) * 100 / capacity
}

/// The shape of the bin-packing page, {0 → 0} and {100 → 10}, with
/// its scores times `MaxNodeScore / MaxCustomPriorityScore` (10), as
/// `requested_to_capacity_ratio.go` builds it.
const SHAPE: [(i64, i64); 2] = [(0, 0), (100, 100)];

/// `BuildBrokenLinearFunction` in `helper/shape_score.go`.
fn broken_linear(p: i64) -> i64 {
    for (i, &(u, s)) in SHAPE.iter().enumerate() {
        if p <= u {
            if i == 0 {
                return SHAPE[0].1;
            }
            let (u0, s0) = SHAPE[i - 1];
            return s0 + (s - s0) * (p - u0) / (u - u0);
        }
    }
    SHAPE[SHAPE.len() - 1].1
}

/// NodeResourcesFit's score for `requested` (the pod included) on
/// `alloc`, cpu and memory at weight 1.
#[allow(clippy::cast_possible_truncation)]
fn fit_score(strategy: Strategy, requested: [i64; 2], alloc: [i64; 2]) -> i64 {
    match strategy {
        Strategy::Least => {
            (least_allocated(requested[0], alloc[0]) + least_allocated(requested[1], alloc[1])) / 2
        }
        Strategy::Most => {
            (most_allocated(requested[0], alloc[0]) + most_allocated(requested[1], alloc[1])) / 2
        }
        Strategy::Ratio => {
            let mut sum = 0;
            let mut weights = 0;
            for (r, a) in requested.iter().zip(alloc) {
                if a == 0 {
                    continue;
                }
                let utilisation = if *r > a { 100 } else { r * 100 / a };
                let score = broken_linear(utilisation);
                if score > 0 {
                    sum += score;
                    weights += 1;
                }
            }
            if weights == 0 {
                0
            } else {
                (sum as f64 / f64::from(weights)).round() as i64
            }
        }
    }
}

/// `balancedResourceScore`: (1 − std) × 100 for two resources.
#[allow(clippy::cast_possible_truncation)]
fn balance_part(requested: [i64; 2], alloc: [i64; 2]) -> i64 {
    let f = |r: i64, a: i64| (r as f64 / a as f64).min(1.0);
    let std = ((f(requested[0], alloc[0]) - f(requested[1], alloc[1])) / 2.0).abs();
    ((1.0 - std) * 100.0) as i64
}

/// `balancedResourceScorer`, with the pod and without.
fn balanced(allocated: [i64; 2], requested: [i64; 2], alloc: [i64; 2]) -> i64 {
    let with = balance_part(requested, alloc);
    let without = balance_part(allocated, alloc);
    50 + (50 + with - without) / 2
}

/// The score of node `i`, with `added` bound there in the model, for a
/// pod of `pod`: fit, balance, and the total with TaintToleration's 300.
fn node_score(strategy: Strategy, i: usize, added: [i64; 2], pod: [i64; 2]) -> (i64, i64, i64) {
    let node = NODES[i];
    let allocated = [node.requested[0] + added[0], node.requested[1] + added[1]];
    let requested = [allocated[0] + pod[0], allocated[1] + pod[1]];
    let fit = fit_score(strategy, requested, node.alloc);
    let bal = balanced(allocated, requested, node.alloc);
    (fit, bal, fit + bal + 300)
}

/// The Filter plugins in order; the first that fails gives its reasons.
fn filter(node: &Node, allocated: [i64; 2], pod: [i64; 2], rules: usize) -> Vec<&'static str> {
    let tolerates = rules == 1 || rules == 3;
    let selects = rules >= 2;
    match node.taint {
        Taint::ControlPlane => return vec![TAINT_REASON],
        Taint::Gpu if !tolerates => return vec![TAINT_REASON],
        _ => {}
    }
    if selects && node.zone != "ams-a" {
        return vec![AFFINITY_REASON];
    }
    let mut out = Vec::new();
    if pod[0] > node.alloc[0] - allocated[0] {
        out.push("Insufficient cpu");
    }
    if pod[1] > node.alloc[1] - allocated[1] {
        out.push("Insufficient memory");
    }
    out
}

fn plugin_of(reason: &str) -> &'static str {
    match reason {
        TAINT_REASON => "TaintToleration",
        AFFINITY_REASON => "NodeAffinity",
        _ => "NodeResourcesFit",
    }
}

/// `FitError.Error()` without the part preemption adds.
fn fit_error(reasons: &[Vec<&'static str>]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for node in reasons {
        for reason in node {
            *counts.entry(*reason).or_default() += 1;
        }
    }
    let mut lines: Vec<String> = counts.iter().map(|(k, v)| format!("{v} {k}")).collect();
    lines.sort();
    format!(
        "0/{} nodes are available: {}.",
        reasons.len(),
        lines.join(", ")
    )
}

/// What one scheduling cycle makes of the pod.
#[derive(Clone, Debug)]
struct Verdict {
    reasons: Vec<Vec<&'static str>>,
    scores: Vec<Option<(i64, i64, i64)>>,
    feasible: usize,
    chosen: Option<usize>,
}

/// Five nodes, a pod to place, and the pods placed so far.
#[derive(Clone, Debug)]
pub struct Score {
    pod: [i64; 2],
    rules: usize,
    strategy: usize,
    added: [[i64; 2]; 5],
    bound: Vec<(usize, [i64; 2], usize)>,
    said: String,
}

impl Score {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self::with_pod([4000, 16 * GIB], 0)
    }

    fn with_pod(pod: [i64; 2], rules: usize) -> Self {
        Self {
            pod,
            rules,
            strategy: 0,
            added: [[0, 0]; 5],
            bound: Vec::new(),
            said: "Press Schedule this pod to bind it where the scheduler would.".to_owned(),
        }
    }

    fn allocated(&self, i: usize) -> [i64; 2] {
        [
            NODES[i].requested[0] + self.added[i][0],
            NODES[i].requested[1] + self.added[i][1],
        ]
    }

    fn verdict(&self) -> Verdict {
        let reasons: Vec<Vec<&'static str>> = NODES
            .iter()
            .enumerate()
            .map(|(i, n)| filter(n, self.allocated(i), self.pod, self.rules))
            .collect();
        let passed: Vec<usize> = (0..NODES.len())
            .filter(|i| reasons[*i].is_empty())
            .collect();
        let mut scores = vec![None; NODES.len()];
        let chosen = match passed.len() {
            0 => None,
            1 => Some(passed[0]),
            _ => {
                let mut best: Option<(usize, i64)> = None;
                for &i in &passed {
                    let s = node_score(STRATEGIES[self.strategy], i, self.added[i], self.pod);
                    scores[i] = Some(s);
                    if best.is_none_or(|(_, b)| s.2 > b) {
                        best = Some((i, s.2));
                    }
                }
                best.map(|(i, _)| i)
            }
        };
        Verdict {
            feasible: passed.len(),
            reasons,
            scores,
            chosen,
        }
    }

    fn message(&self) -> String {
        fit_error(&self.verdict().reasons)
    }

    fn bind(&mut self) {
        let v = self.verdict();
        if let Some(i) = v.chosen {
            self.added[i][0] += self.pod[0];
            self.added[i][1] += self.pod[1];
            self.bound.push((i, self.pod, self.rules));
            self.said = match v.scores[i] {
                Some((_, _, total)) => format!(
                    "Bound to {} with a score of {total}; its requests now count there.",
                    NODES[i].name
                ),
                None => format!(
                    "Bound to {}, the only node left, without scoring; its requests now count there.",
                    NODES[i].name
                ),
            };
        } else {
            self.said = format!("Pending: {}", fit_error(&v.reasons));
        }
    }

    /// Whether the last two pods bound were tasks of 4 CPU and 16 GiB with
    /// no rules, on one node.
    fn packed(&self) -> bool {
        let n = self.bound.len();
        n >= 2 && {
            let (a, pa, ra) = self.bound[n - 2];
            let (b, pb, rb) = self.bound[n - 1];
            a == b && pa == [4000, 16 * GIB] && pb == pa && ra == 0 && rb == 0
        }
    }
}

impl Figure for Score {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let v = self.verdict();
        svg.text(
            (4.0, 13.0),
            "lf-small lf-muted",
            &format!(
                "Pod: {} CPU, {}, {}; {}",
                cpus(self.pod[0]),
                gib(self.pod[1]),
                RULES_SAID[self.rules],
                STRATEGY_NAMES[self.strategy]
            ),
        );
        for (i, node) in NODES.iter().enumerate() {
            let y = 22.0 + 52.0 * i as f64;
            let passes = v.reasons[i].is_empty();
            let chosen = v.chosen == Some(i);
            let class = match (passes, chosen) {
                (true, true) => "lf-box lf-chosen",
                (true, false) => "lf-box",
                _ => "lf-soft",
            };
            svg.rect((2.0, y, 396.0, 48.0), 4.0, class);
            svg.text((8.0, y + 15.0), "lf-small lf-bold", node.name);
            let taint = match node.taint {
                Taint::None => "",
                Taint::ControlPlane => ", control-plane taint",
                Taint::Gpu => ", GPU taint",
            };
            svg.text(
                (52.0, y + 15.0),
                "lf-tiny lf-muted",
                &format!(
                    "{} CPU, {}, {}{taint}",
                    cpus(node.alloc[0]),
                    gib(node.alloc[1]),
                    node.zone
                ),
            );
            let used = self.allocated(i);
            for (r, (label, row)) in [("cpu", 29.0), ("mem", 41.0)].into_iter().enumerate() {
                let cap = node.alloc[r] as f64;
                let w_used = 80.0 * (used[r] as f64 / cap).min(1.0);
                svg.text((8.0, y + row), "lf-tiny", label);
                svg.rect((30.0, y + row - 7.0, 80.0, 7.0), 1.0, "lf-soft");
                svg.rect((30.0, y + row - 7.0, w_used, 7.0), 1.0, "lf-c1");
                if passes {
                    let w_pod = (80.0 * self.pod[r] as f64 / cap).min(80.0 - w_used);
                    svg.rect((30.0 + w_used, y + row - 7.0, w_pod, 7.0), 1.0, "lf-c3");
                }
                let amount = |m: i64| {
                    if r == 0 {
                        cpus(m)
                    } else {
                        format!("{}", m / GIB)
                    }
                };
                let unit = if r == 0 { "CPU" } else { "GiB" };
                let text = if passes {
                    format!(
                        "{} + {} of {} {unit}",
                        amount(used[r]),
                        amount(self.pod[r]),
                        amount(node.alloc[r])
                    )
                } else {
                    format!("{} of {} {unit}", amount(used[r]), amount(node.alloc[r]))
                };
                svg.text((114.0, y + row), "lf-tiny", &text);
            }
            if passes {
                match v.scores[i] {
                    Some((fit, bal, total)) => {
                        svg.text(
                            (392.0, y + 15.0),
                            "lf-end lf-small lf-bold",
                            &format!("score {total}{}", if chosen { ", chosen" } else { "" }),
                        );
                        svg.text(
                            (392.0, y + 29.0),
                            "lf-end lf-tiny",
                            &format!("fit {fit} + balance {bal} + taints 300"),
                        );
                    }
                    None => {
                        svg.text(
                            (392.0, y + 15.0),
                            "lf-end lf-small lf-bold",
                            "the only node left, chosen",
                        );
                        svg.text((392.0, y + 29.0), "lf-end lf-tiny", "no scoring needed");
                    }
                }
            } else {
                svg.text(
                    (392.0, y + 15.0),
                    "lf-end lf-small lf-bad",
                    &format!("struck by {}", plugin_of(v.reasons[i][0])),
                );
                for (k, reason) in v.reasons[i].iter().enumerate() {
                    svg.text(
                        (392.0, y + 29.0 + 12.0 * k as f64),
                        "lf-end lf-tiny lf-bad",
                        reason,
                    );
                }
            }
        }
        let message = if v.feasible == 0 {
            fit_error(&v.reasons)
        } else {
            self.said.clone()
        };
        for (k, line) in wrap(&message, 66).iter().take(2).enumerate() {
            svg.text((4.0, 294.0 + 13.0 * k as f64), "lf-small", line);
        }
        svg.hit("bind", "Schedule this pod", |s| {
            s.rect((4.0, 314.0, 130.0, 22.0), 4.0, "lf-bit");
            s.text((69.0, 329.0), "lf-mid lf-small", "Schedule this pod");
        });
        svg.hit("reset", "Start again", |s| {
            s.rect((140.0, 314.0, 90.0, 22.0), 4.0, "lf-bit");
            s.text((185.0, 329.0), "lf-mid lf-small", "Start again");
        });
        svg.text(
            (392.0, 329.0),
            "lf-end lf-small lf-muted",
            &counted(self.bound.len(), "pod bound", "pods bound"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cpu",
                "CPU request",
                (0.5, 16.0, 0.5),
                self.pod[0] as f64 / 1000.0,
                format!("{} CPU", cpus(self.pod[0])),
            ),
            slider(
                "mem",
                "Memory request",
                (1.0, 64.0, 1.0),
                (self.pod[1] / GIB) as f64,
                gib(self.pod[1]),
            ),
            pick("rules", "Rules", &RULES, self.rules),
            pick("strategy", "Scoring", &STRATEGY_NAMES, self.strategy),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("cpu") {
            self.pod[0] = i64::from(stop(v * 2.0, 1, 32)) * 500;
        }
        if let Some(v) = action.set("mem") {
            self.pod[1] = i64::from(stop(v, 1, 64)) * GIB;
        }
        if let Some(i) = action.picked("rules")
            && i < RULES.len()
        {
            self.rules = i;
        }
        if let Some(i) = action.picked("strategy")
            && i < STRATEGIES.len()
        {
            self.strategy = i;
        }
        if action.hit("bind").is_some() {
            self.bind();
        }
        if action.hit("reset").is_some() {
            let (pod, rules, strategy) = (self.pod, self.rules, self.strategy);
            *self = Self::with_pod(pod, rules);
            self.strategy = strategy;
        }
    }

    fn readout(&self) -> String {
        let v = self.verdict();
        let pod = format!(
            "A pod of {} CPU and {} with {}",
            cpus(self.pod[0]),
            gib(self.pod[1]),
            RULES_SAID[self.rules]
        );
        match (v.chosen, v.feasible) {
            (None, _) => format!("{pod} passes no node: {}", fit_error(&v.reasons)),
            (Some(i), 1) => format!(
                "{pod} passes only {}, which is chosen without scoring.",
                NODES[i].name
            ),
            (Some(i), k) => format!(
                "{pod} passes {k} of 5 nodes, and {} scores {} highest at {}, so it would be bound there.",
                STRATEGY_NAMES[self.strategy],
                NODES[i].name,
                v.scores[i].map_or(0, |s| s.2)
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "feasible" => is(want, self.verdict().feasible as f64),
            "packed" => flag(want, self.packed()),
            _ => false,
        })
    }
}

// Requests, limits, QoS classes and eviction.

const NODE_MEMORY: i64 = 64 * GIB;
const THRESHOLD: i64 = 100;

/// A pod of the eviction figure: fixed use, priority, and the requests
/// and limits each setting gives it ([millicores, MiB]).
#[derive(Clone, Copy, Debug)]
struct Tenant {
    name: &'static str,
    priority: i64,
    uses: i64,
    request: [i64; 2],
    limit: [i64; 2],
    start: usize,
}

const TENANTS: [Tenant; 4] = [
    Tenant {
        name: "build-0",
        priority: 0,
        uses: 12 * GIB,
        request: [2000, 8 * GIB],
        limit: [4000, 16 * GIB],
        start: 4,
    },
    Tenant {
        name: "notebook",
        priority: 0,
        uses: 6 * GIB,
        request: [1000, 4 * GIB],
        limit: [4000, 8 * GIB],
        start: 3,
    },
    Tenant {
        name: "serving",
        priority: 1000,
        uses: 8 * GIB,
        request: [2000, 8 * GIB],
        limit: [4000, 12 * GIB],
        start: 0,
    },
    Tenant {
        name: "prep",
        priority: 0,
        uses: 10 * GIB,
        request: [2000, 8 * GIB],
        limit: [4000, 12 * GIB],
        start: 0,
    },
];

const SETTINGS: [&str; 5] = [
    "none",
    "requests only",
    "limits only",
    "requests < limits",
    "requests = limits",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Guaranteed,
    Burstable,
    BestEffort,
}

impl Class {
    fn name(self) -> &'static str {
        match self {
            Self::Guaranteed => "Guaranteed",
            Self::Burstable => "Burstable",
            Self::BestEffort => "BestEffort",
        }
    }
}

/// Requests and limits after defaulting, for a setting.
fn resources(t: &Tenant, setting: usize) -> (Option<[i64; 2]>, Option<[i64; 2]>) {
    match setting {
        0 => (None, None),
        1 => (Some(t.request), None),
        2 => (Some(t.limit), Some(t.limit)),
        3 => (Some(t.request), Some(t.limit)),
        _ => (Some(t.limit), Some(t.limit)),
    }
}

/// `ComputePodQOS` for one container whose cpu and memory are set alike.
fn qos_class(request: Option<[i64; 2]>, limit: Option<[i64; 2]>) -> Class {
    match (request, limit) {
        (None, None) => Class::BestEffort,
        (Some(r), Some(l)) if r == l => Class::Guaranteed,
        _ => Class::Burstable,
    }
}

/// `policy.go` for a Burstable container requesting `mib`.
fn burstable_oom(mib: i64) -> i64 {
    let adj = 1000 - (1000 * mib) / NODE_MEMORY;
    if adj < 3 {
        3
    } else if adj == 1000 {
        999
    } else {
        adj
    }
}

fn oom_adj(class: Class, request_mib: i64) -> i64 {
    match class {
        Class::Guaranteed => -997,
        Class::BestEffort => 1000,
        Class::Burstable => burstable_oom(request_mib),
    }
}

/// `MilliCPUToShares`: at least 2.
fn cpu_shares(milli: i64) -> i64 {
    (milli * 1024 / 1000).max(2)
}

/// `getCPUWeight` in `cgroup_manager_linux.go`.
fn cpu_weight(shares: i64) -> i64 {
    if shares >= 262_144 {
        10_000
    } else {
        1 + ((shares - 2) * 9999) / 262_142
    }
}

/// The pod cgroup's `cpu.weight`, `cpu.max` and `memory.max`.
fn cgroup_files(request: Option<[i64; 2]>, limit: Option<[i64; 2]>) -> (i64, String, String) {
    let shares = request.map_or(2, |r| cpu_shares(r[0]));
    let cpu_max = limit.map_or_else(
        || "max 100000".to_owned(),
        |l| format!("{} 100000", (l[0] * 100).max(1000)),
    );
    let memory_max = limit.map_or_else(|| "max".to_owned(), |l| gib(l[1]));
    (cpu_weight(shares), cpu_max, memory_max)
}

/// One node's four pods and what is used outside them.
#[derive(Clone, Debug)]
pub struct Qos {
    settings: [usize; 4],
    chosen: usize,
    outside: i64,
}

impl Qos {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            settings: [
                TENANTS[0].start,
                TENANTS[1].start,
                TENANTS[2].start,
                TENANTS[3].start,
            ],
            chosen: 1,
            outside: 8 * GIB,
        }
    }

    fn class(&self, i: usize) -> Class {
        let (r, l) = resources(&TENANTS[i], self.settings[i]);
        qos_class(r, l)
    }

    fn request_mib(&self, i: usize) -> i64 {
        resources(&TENANTS[i], self.settings[i])
            .0
            .map_or(0, |r| r[1])
    }

    /// `rankMemoryPressure`: over the request first, then lower priority,
    /// then further over the request.
    fn rank_key(&self, i: usize) -> (bool, i64, i64) {
        let t = &TENANTS[i];
        let request = self.request_mib(i);
        (t.uses <= request, t.priority, -(t.uses - request))
    }

    /// The pods in the order the kubelet would evict them all.
    fn ranking(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..TENANTS.len()).collect();
        order.sort_by_key(|i| self.rank_key(*i));
        order
    }

    fn available(&self, gone: &[usize]) -> i64 {
        let used: i64 = (0..TENANTS.len())
            .filter(|i| !gone.contains(i))
            .map(|i| TENANTS[i].uses)
            .sum();
        NODE_MEMORY - used - self.outside
    }

    /// The pods evicted, one a round, until memory.available ≥ 100Mi.
    fn evictions(&self) -> Vec<usize> {
        let mut gone = Vec::new();
        for i in self.ranking() {
            if self.available(&gone) >= THRESHOLD {
                break;
            }
            gone.push(i);
        }
        gone
    }

    fn line(&self, i: usize) -> String {
        let (r, l) = resources(&TENANTS[i], self.settings[i]);
        let show = |x: Option<[i64; 2]>| {
            x.map_or_else(
                || "none".to_owned(),
                |v| format!("{} CPU, {}", cpus(v[0]), gib(v[1])),
            )
        };
        format!("requests {}; limits {}", show(r), show(l))
    }
}

impl Figure for Qos {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let gone = self.evictions();
        svg.text(
            (4.0, 12.0),
            "lf-small lf-muted",
            "Node cpu-2, 64 GiB; the kubelet evicts below 100Mi available",
        );
        let scale = 392.0 / NODE_MEMORY as f64;
        svg.rect((4.0, 18.0, 392.0, 14.0), 2.0, "lf-soft");
        let mut x: f64 = 4.0;
        for (i, t) in TENANTS.iter().enumerate() {
            if gone.contains(&i) {
                continue;
            }
            let w = (t.uses as f64 * scale).min((396.0 - x).max(0.0));
            svg.rect((x, 18.0, w, 14.0), 0.0, &format!("lf-c{}", i + 1));
            x += w;
        }
        let w = (self.outside as f64 * scale).min((396.0 - x).max(0.0));
        svg.rect((x, 18.0, w, 14.0), 0.0, "lf-c5");
        let available = self.available(&gone);
        let status = if gone.is_empty() {
            "above the threshold".to_owned()
        } else {
            format!("after {}", counted(gone.len(), "eviction", "evictions"))
        };
        let avail_text = if available < 0 {
            format!("−{}", gib(-available))
        } else {
            gib(available)
        };
        svg.text(
            (4.0, 45.0),
            "lf-small",
            &format!(
                "memory.available {avail_text}, {status}; outside the pods {}",
                gib(self.outside)
            ),
        );
        for (i, t) in TENANTS.iter().enumerate() {
            let y = 52.0 + 60.0 * i as f64;
            let class = self.class(i);
            let (r, l) = resources(t, self.settings[i]);
            let (weight, cpu_max, memory_max) = cgroup_files(r, l);
            let evicted = gone.iter().position(|g| *g == i);
            let box_class = if evicted.is_some() {
                "lf-soft"
            } else if i == self.chosen {
                "lf-box lf-chosen"
            } else {
                "lf-box"
            };
            let setting = SETTINGS[self.settings[i]];
            let line = self.line(i);
            let adj = oom_adj(class, self.request_mib(i));
            svg.hit(&format!("pod-{i}"), &format!("Choose {}", t.name), |s| {
                s.rect((2.0, y, 396.0, 56.0), 4.0, box_class);
                s.rect((8.0, y + 5.0, 10.0, 10.0), 2.0, &format!("lf-c{}", i + 1));
                s.text((24.0, y + 14.0), "lf-small lf-bold", t.name);
                s.text((392.0, y + 14.0), "lf-end lf-small lf-bold", class.name());
                s.text(
                    (8.0, y + 26.0),
                    "lf-tiny",
                    &format!("priority {}; {setting}; uses {}", t.priority, gib(t.uses)),
                );
                s.text(
                    (392.0, y + 26.0),
                    "lf-end lf-tiny",
                    &format!("oom_score_adj {adj}"),
                );
                s.text((8.0, y + 38.0), "lf-tiny", &line);
                if let Some(k) = evicted {
                    s.text(
                        (392.0, y + 38.0),
                        "lf-end lf-tiny lf-bad",
                        &format!("evicted {}", nth(k + 1)),
                    );
                }
                s.text(
                    (8.0, y + 50.0),
                    "lf-tiny lf-mono",
                    &format!("cpu.weight {weight}, cpu.max {cpu_max}, memory.max {memory_max}"),
                );
            });
        }
        let names: Vec<&str> = gone.iter().map(|i| TENANTS[*i].name).collect();
        let message = if gone.is_empty() {
            format!("Nothing is evicted: memory.available is {avail_text}, above 100Mi.")
        } else if available < THRESHOLD {
            format!(
                "The kubelet evicts {} in turn, one a round, and memory.available is still {avail_text}.",
                names.join(", then ")
            )
        } else {
            format!(
                "The kubelet evicts {} in turn, one a round, until memory.available is {avail_text}.",
                names.join(", then ")
            )
        };
        for (k, line) in wrap(&message, 64).iter().take(3).enumerate() {
            svg.text((4.0, 306.0 + 14.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = TENANTS.iter().map(|t| t.name).collect();
        vec![
            pick("pod", "Pod", &names, self.chosen),
            pick("res", "Resources", &SETTINGS, self.settings[self.chosen]),
            slider(
                "outside",
                "Memory used outside the pods",
                (0.0, 60.0, 1.0),
                (self.outside / GIB) as f64,
                gib(self.outside),
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("pod")
            && i < TENANTS.len()
        {
            self.chosen = i;
        }
        if let Some(i) = action.hit("pod-").and_then(|s| s.parse::<usize>().ok())
            && i < TENANTS.len()
        {
            self.chosen = i;
        }
        if let Some(i) = action.picked("res")
            && i < SETTINGS.len()
        {
            self.settings[self.chosen] = i;
        }
        if let Some(v) = action.set("outside") {
            self.outside = i64::from(stop(v, 0, 60)) * GIB;
        }
        if action.pressed() == Some("reset") {
            *self = Self::new(&fig("k8s-qos"));
        }
    }

    fn readout(&self) -> String {
        let gone = self.evictions();
        let classes: Vec<String> = (0..TENANTS.len())
            .map(|i| format!("{} {}", TENANTS[i].name, self.class(i).name()))
            .collect();
        let evicted = if gone.is_empty() {
            "and nothing is evicted".to_owned()
        } else {
            let names: Vec<&str> = gone.iter().map(|i| TENANTS[*i].name).collect();
            format!("and the kubelet evicts {}", names.join(", then "))
        };
        format!(
            "With {} used outside the pods, the classes are {}, {evicted}.",
            gib(self.outside),
            classes.join(", ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "notebook" => want == self.class(1).name(),
            "nbrequests" => flag(want, matches!(self.settings[1], 1 | 3 | 4)),
            "evicted" => is(want, self.evictions().len() as f64),
            _ => false,
        })
    }
}

// Pod by pod against gangs.

/// Steps a job trains before it frees its GPUs.
const RUN: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Worker {
    Waiting,
    Bound,
    Done,
}

/// Jobs of `size` one-GPU workers arriving one pod a step on `gpus` free
/// GPUs, placed pod by pod or as gangs of `size`.
#[derive(Clone, Debug)]
struct Sim {
    size: usize,
    gang: bool,
    jobs: usize,
    /// The job of each pod, in the order they are created.
    arrivals: Vec<usize>,
    state: Vec<Worker>,
    slots: Vec<Option<usize>>,
    started: Vec<Option<u32>>,
    finished: Vec<bool>,
    created: usize,
    step: u32,
}

impl Sim {
    fn new(gpus: usize, size: usize, gang: bool, arrivals: Vec<usize>) -> Self {
        let jobs = arrivals.iter().max().map_or(0, |m| m + 1);
        Self {
            size,
            gang,
            jobs,
            state: vec![Worker::Waiting; arrivals.len()],
            arrivals,
            slots: vec![None; gpus],
            started: vec![None; jobs],
            finished: vec![false; jobs],
            created: 0,
            step: 0,
        }
    }

    fn interleaved(gpus: usize, jobs: usize, size: usize, gang: bool) -> Self {
        let arrivals = (0..size).flat_map(|_| 0..jobs).collect();
        Self::new(gpus, size, gang, arrivals)
    }

    fn in_turn(gpus: usize, jobs: usize, size: usize, gang: bool) -> Self {
        let arrivals = (0..jobs)
            .flat_map(|j| std::iter::repeat_n(j, size))
            .collect();
        Self::new(gpus, size, gang, arrivals)
    }

    fn free(&self) -> usize {
        self.slots.iter().filter(|s| s.is_none()).count()
    }

    fn mine(&self, job: usize) -> Vec<usize> {
        (0..self.created)
            .filter(|p| self.arrivals[*p] == job)
            .collect()
    }

    fn label(&self, p: usize) -> String {
        let job = self.arrivals[p];
        let k = (0..p).filter(|q| self.arrivals[*q] == job).count();
        format!("{}{k}", char::from(b'A' + job as u8))
    }

    fn bind(&mut self, p: usize) {
        if let Some(slot) = self.slots.iter_mut().find(|s| s.is_none()) {
            *slot = Some(p);
            self.state[p] = Worker::Bound;
        }
    }

    fn running(&self, job: usize) -> bool {
        self.started[job].is_some() && !self.finished[job]
    }

    /// Whether a pass of the scheduler would bind anything now.
    fn could_bind(&self) -> bool {
        if self.gang {
            (0..self.jobs).any(|j| {
                let mine = self.mine(j);
                mine.len() >= self.size
                    && mine.iter().all(|p| self.state[*p] == Worker::Waiting)
                    && self.free() >= mine.len()
            })
        } else {
            self.free() > 0 && (0..self.created).any(|p| self.state[p] == Worker::Waiting)
        }
    }

    fn deadlocked(&self) -> bool {
        self.created == self.arrivals.len()
            && !(0..self.jobs).any(|j| self.running(j))
            && (0..self.created).any(|p| self.state[p] == Worker::Waiting)
            && !self.could_bind()
    }

    fn done(&self) -> bool {
        self.finished.iter().all(|f| *f)
    }

    /// One step: a pod is created, the scheduler runs, jobs train or end.
    /// Returns what happened.
    fn advance(&mut self) -> Vec<String> {
        let mut said = Vec::new();
        if self.done() || self.deadlocked() {
            return said;
        }
        self.step += 1;
        if self.created < self.arrivals.len() {
            self.created += 1;
            said.push(format!("{} is created", self.label(self.created - 1)));
        }
        if self.gang {
            for j in 0..self.jobs {
                let mine = self.mine(j);
                let waiting = mine.iter().all(|p| self.state[*p] == Worker::Waiting);
                if mine.len() >= self.size && waiting {
                    if self.free() >= mine.len() {
                        for &p in &mine {
                            self.bind(p);
                        }
                        said.push(format!(
                            "job {}'s group of {} is placed whole",
                            char::from(b'A' + j as u8),
                            self.size
                        ));
                    } else {
                        said.push(format!(
                            "job {}'s group waits: {} GPUs free, {} needed",
                            char::from(b'A' + j as u8),
                            self.free(),
                            self.size
                        ));
                    }
                }
            }
        } else {
            for p in 0..self.created {
                if self.state[p] == Worker::Waiting {
                    if self.free() > 0 {
                        self.bind(p);
                        said.push(format!("{} is bound to a GPU", self.label(p)));
                    } else {
                        said.push(format!("{} finds no free GPU", self.label(p)));
                    }
                }
            }
        }
        for j in 0..self.jobs {
            let name = char::from(b'A' + j as u8);
            if self.finished[j] {
                continue;
            }
            match self.started[j] {
                None => {
                    let bound = (0..self.created)
                        .filter(|p| self.arrivals[*p] == j && self.state[*p] == Worker::Bound)
                        .count();
                    if bound == self.size {
                        self.started[j] = Some(self.step);
                        said.push(format!("job {name} has all its workers and trains"));
                    }
                }
                Some(s) if self.step >= s + RUN => {
                    self.finished[j] = true;
                    for p in 0..self.arrivals.len() {
                        if self.arrivals[p] == j {
                            self.state[p] = Worker::Done;
                        }
                    }
                    for slot in &mut self.slots {
                        if slot.is_some_and(|p| self.arrivals[p] == j) {
                            *slot = None;
                        }
                    }
                    said.push(format!("job {name} finishes and frees its GPUs"));
                }
                Some(_) => {}
            }
        }
        said
    }

    /// Steps until done or stuck; the pods bound at the end.
    fn run_out(mut self) -> usize {
        while !self.done() && !self.deadlocked() && self.step < 1000 {
            self.advance();
        }
        self.state.iter().filter(|s| **s == Worker::Bound).count()
    }

    fn deadlocks(mut self) -> bool {
        while !self.done() && !self.deadlocked() && self.step < 1000 {
            self.advance();
        }
        self.deadlocked()
    }

    fn placed(&self, job: usize) -> usize {
        (0..self.created)
            .filter(|p| self.arrivals[*p] == job && self.state[*p] == Worker::Bound)
            .count()
    }
}

/// The fewest free GPUs with which `jobs` jobs of `size` workers,
/// arriving interleaved, do not deadlock under the default scheduler.
fn least_safe_gpus(jobs: usize, size: usize) -> usize {
    (1..=jobs * size)
        .find(|g| !Sim::interleaved(*g, jobs, size, false).deadlocks())
        .unwrap_or(jobs * size)
}

const GANG_GPUS: usize = 6;
const SCHEDULERS: [&str; 2] = ["default, pod by pod", "gang, minCount 4"];
const ARRIVALS: [&str; 2] = ["job A, then job B", "interleaved"];

/// Two training jobs on six free GPUs.
#[derive(Clone, Debug)]
pub struct Gang {
    gang: bool,
    interleaved: bool,
    sim: Sim,
    said: String,
}

impl Gang {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self::with(false, false)
    }

    fn with(gang: bool, interleaved: bool) -> Self {
        let sim = if interleaved {
            Sim::interleaved(GANG_GPUS, 2, 4, gang)
        } else {
            Sim::in_turn(GANG_GPUS, 2, 4, gang)
        };
        Self {
            gang,
            interleaved,
            sim,
            said: "Press Next step to create the first pod.".to_owned(),
        }
    }

    fn job_status(&self, j: usize) -> String {
        let s = &self.sim;
        if s.finished[j] {
            "finished; its GPUs are free".to_owned()
        } else if s.running(j) {
            "all 4 placed: training".to_owned()
        } else {
            let placed = s.placed(j);
            let made = s.mine(j).len();
            if placed > 0 {
                format!("{placed} of 4 placed, waiting for its peers")
            } else if made > 0 {
                format!("{made} of 4 created, none placed")
            } else {
                "no pod yet".to_owned()
            }
        }
    }
}

impl Figure for Gang {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let s = &self.sim;
        svg.text(
            (4.0, 12.0),
            "lf-small lf-muted",
            &format!(
                "Scheduler: {}; arrival: {}",
                SCHEDULERS[usize::from(self.gang)],
                ARRIVALS[usize::from(self.interleaved)]
            ),
        );
        svg.text(
            (396.0, 12.0),
            "lf-end lf-small lf-muted",
            &format!("step {}", s.step),
        );
        // Free GPU k is drawn at node, place.
        let place = |k: usize| -> (usize, usize) { if k < 4 { (0, k) } else { (1, k - 2) } };
        for (n, name) in ["gpu-1", "gpu-2"].into_iter().enumerate() {
            let x0 = 4.0 + 202.0 * n as f64;
            svg.rect((x0, 20.0, 190.0, 84.0), 4.0, "lf-box");
            svg.text((x0 + 8.0, 35.0), "lf-small lf-bold", name);
            svg.text((x0 + 52.0, 35.0), "lf-tiny lf-muted", "4 GPUs");
            if n == 1 {
                for k in 0..2 {
                    let x = x0 + 8.0 + 45.0 * k as f64;
                    svg.rect((x, 44.0, 40.0, 50.0), 3.0, "lf-soft");
                    svg.text((x + 20.0, 66.0), "lf-mid lf-tiny", "sweep");
                    svg.text((x + 20.0, 80.0), "lf-mid lf-tiny lf-muted", "trial");
                }
            }
        }
        for (k, slot) in s.slots.iter().enumerate() {
            let (n, at) = place(k);
            let x = 4.0 + 202.0 * n as f64 + 8.0 + 45.0 * at as f64;
            let (class, top, under) = match slot {
                None => ("lf-box", String::new(), "free"),
                Some(p) if s.running(s.arrivals[*p]) => ("lf-c1", s.label(*p), "trains"),
                Some(p) => ("lf-fill-warn", s.label(*p), "idle"),
            };
            svg.rect((x, 44.0, 40.0, 50.0), 3.0, class);
            if !top.is_empty() {
                svg.text((x + 20.0, 66.0), "lf-mid lf-small lf-bold", &top);
            }
            svg.text((x + 20.0, 84.0), "lf-mid lf-tiny", under);
        }
        for j in 0..2 {
            let y = 116.0 + 46.0 * j as f64;
            let name = char::from(b'A' + j as u8);
            svg.text((4.0, y + 12.0), "lf-small lf-bold", &format!("Job {name}"));
            svg.text((52.0, y + 12.0), "lf-small", &self.job_status(j));
            for k in 0..4 {
                let x = 52.0 + 44.0 * k as f64;
                let p = (0..s.arrivals.len())
                    .filter(|p| s.arrivals[*p] == j)
                    .nth(k)
                    .unwrap_or(0);
                let (class, word) = if p >= s.created {
                    ("lf-soft", "not yet")
                } else {
                    match s.state[p] {
                        Worker::Waiting => ("lf-box", "pending"),
                        Worker::Bound if s.running(j) => ("lf-c1", "trains"),
                        Worker::Bound => ("lf-fill-warn", "idle"),
                        Worker::Done => ("lf-fill-good", "done"),
                    }
                };
                svg.rect((x, y + 18.0, 40.0, 24.0), 3.0, class);
                svg.text(
                    (x + 20.0, y + 28.0),
                    "lf-mid lf-tiny lf-bold",
                    &format!("{name}{k}"),
                );
                svg.text((x + 20.0, y + 39.0), "lf-mid lf-tiny", word);
            }
        }
        let pending: Vec<String> = (0..s.created)
            .filter(|p| s.state[*p] == Worker::Waiting)
            .map(|p| s.label(p))
            .collect();
        svg.text(
            (4.0, 222.0),
            "lf-small",
            &format!(
                "Pending: {}; {} of 6 GPUs free",
                if pending.is_empty() {
                    "none".to_owned()
                } else {
                    pending.join(", ")
                },
                s.free()
            ),
        );
        if s.deadlocked() {
            svg.rect((4.0, 230.0, 392.0, 24.0), 4.0, "lf-fill-bad");
            svg.text(
                (200.0, 246.0),
                "lf-mid lf-small lf-bold",
                "Deadlock: GPUs held, and no job can ever train",
            );
        } else if s.done() {
            svg.rect((4.0, 230.0, 392.0, 24.0), 4.0, "lf-fill-good");
            svg.text(
                (200.0, 246.0),
                "lf-mid lf-small lf-bold",
                "Both jobs have trained and finished",
            );
        }
        for (k, line) in wrap(&self.said, 64).iter().take(5).enumerate() {
            svg.text((4.0, 272.0 + 14.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let s = &self.sim;
        vec![
            pick(
                "scheduler",
                "Scheduler",
                &SCHEDULERS,
                usize::from(self.gang),
            ),
            pick(
                "arrival",
                "Arrival",
                &ARRIVALS,
                usize::from(self.interleaved),
            ),
            button("step", "Next step", !s.done() && !s.deadlocked()),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("scheduler") {
            *self = Self::with(i == 1, self.interleaved);
        }
        if let Some(i) = action.picked("arrival") {
            *self = Self::with(self.gang, i == 1);
        }
        match action.pressed() {
            Some("step") => {
                let said = self.sim.advance();
                self.said = if said.is_empty() {
                    "Nothing changes any more.".to_owned()
                } else {
                    let mut text = format!("Step {}: {}.", self.sim.step, said.join("; "));
                    if self.sim.deadlocked() {
                        text.push_str(" Nothing can change now: a deadlock.");
                    }
                    text
                };
            }
            Some("reset") => *self = Self::with(self.gang, self.interleaved),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let s = &self.sim;
        let end = if s.deadlocked() {
            ", and it is a deadlock"
        } else if s.done() {
            ", and both jobs are done"
        } else {
            ""
        };
        format!(
            "At step {} under the {} scheduler (job A: {}; job B: {}), {} of 6 GPUs are free{end}.",
            s.step,
            if self.gang { "gang" } else { "default" },
            self.job_status(0),
            self.job_status(1),
            s.free()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "deadlock" => flag(want, self.sim.deadlocked()),
            "done" => flag(want, self.sim.done()),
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

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_numbers_of_the_text() {
        let task = [4000, 16 * GIB];
        // cpu-2: 8 of 16 CPU, 32 of 64 GiB with the task: 50 and 50.
        assert_eq!(node_score(Strategy::Least, 2, [0, 0], task), (50, 75, 425));
        // cpu-1: 10/16 → 37, 36/64 → 43, so 40.
        assert_eq!(node_score(Strategy::Least, 1, [0, 0], task), (40, 75, 415));
        assert_eq!(node_score(Strategy::Least, 3, [0, 0], task), (25, 75, 400));
        // MostAllocated: cpu-3 at 12/16 and 48/64, then full.
        assert_eq!(node_score(Strategy::Most, 3, [0, 0], task).2, 450);
        assert_eq!(node_score(Strategy::Most, 3, task, task).2, 475);
        // LeastAllocated's second task: cpu-1 415 against cpu-2's 400.
        assert_eq!(node_score(Strategy::Least, 2, task, task).2, 400);
        // The question: 50 and 56 (56.25), 53; without the pod 62 and 68.
        assert_eq!(
            fit_score(Strategy::Least, [8000, 28 * GIB], [16_000, 64 * GIB]),
            53
        );
        assert_eq!(
            fit_score(Strategy::Least, [6000, 20 * GIB], [16_000, 64 * GIB]),
            65
        );
        assert_eq!(
            Score::with_pod([12_500, 16 * GIB], 0).message(),
            "0/5 nodes are available: 2 node(s) had untolerated taint(s), 3 Insufficient cpu."
        );
        assert_eq!(after_lost_delete(false), 4);
        assert_eq!(after_lost_delete(true), 5);
        assert_eq!(cpu_shares(4000), 4096);
        assert_eq!(cpu_weight(4096), 157);
        assert_eq!(cpu_weight(cpu_shares(1000)), 39);
        assert_eq!(cpu_weight(2), 1);
        assert_eq!(cpu_weight(262_144), 10_000);
        assert_eq!(burstable_oom(4 * GIB), 938);
        // The bounds of policy.go: 999 for a tiny request, 3 for a huge one.
        assert_eq!(burstable_oom(1), 999);
        assert_eq!(burstable_oom(64 * GIB), 3);
        assert_eq!(burstable_oom(63 * GIB + 1000), 3);
        assert_eq!(least_safe_gpus(3, 4), 10);
        assert_eq!(Sim::interleaved(6, 2, 4, false).run_out(), 6);
        assert_eq!(Sim::interleaved(9, 3, 4, false).run_out(), 9);
        assert_eq!(wrap("a bb ccc dd", 6), vec!["a bb", "ccc dd"]);
        assert_eq!(gib(12 * GIB + 512), "12.5 GiB");
        assert_eq!(cpus(500), "0.5");
    }

    #[test]
    fn the_lesson_holds_its_shape() {
        let lesson = kubernetes();
        let n = lesson.steps.len();
        assert!((22..=25).contains(&n), "{n} steps");
        assert_eq!(lesson.questions().count(), 10);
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
        match lesson.steps.last() {
            Some(learn_types::Step::Text { body }) => {
                assert!(body.starts_with("**What you can do now**"));
                assert!(body.ends_with("Next: GPUs, which Kubernetes did not know about."));
            }
            _ => panic!("the lesson must end with text"),
        }
    }

    // The control loop.

    #[test]
    fn a_lost_event_is_repaired_by_the_level_loop() {
        let mut f = Loop::new(&fig("k8s-loop"));
        assert!(!f.reached("repaired=1"));
        f.act(&press("drop"));
        f.act(&hit("pod-0"));
        f.act(&press("step"));
        assert_eq!(f.pods.len(), 2);
        assert!(!f.queued);
        f.act(&hit("resync"));
        f.act(&press("step"));
        assert_eq!(f.pods.len(), 3);
        assert!(f.reached("repaired=1&pods=3"));
        // Or by the next event of another kind.
        let mut g = Loop::new(&fig("k8s-loop"));
        g.act(&press("drop"));
        g.act(&hit("pod-1"));
        g.act(&hit("pod-2"));
        g.act(&press("step"));
        assert!(g.reached("repaired=1&pods=3"));
    }

    #[test]
    fn the_edge_toy_keeps_its_gap() {
        // After a lost deletion, every delivered event keeps the toy one
        // short, whatever the order of kills and scales to 1..=6.
        let actions: Vec<Option<u32>> = std::iter::once(None).chain((1..=6).map(Some)).collect();
        for a in &actions {
            for b in &actions {
                for c in &actions {
                    let mut f = Loop::start(false);
                    f.act(&press("drop"));
                    f.kill(0);
                    for step in [a, b, c] {
                        match step {
                            None => {
                                if let Some(&id) = f.pods.first() {
                                    f.kill(id);
                                }
                            }
                            Some(n) => f.scale(*n),
                        }
                        f.run();
                    }
                    assert_eq!(f.pods.len() + 1, f.desired as usize, "{a:?} {b:?} {c:?}");
                    assert!(!f.repaired);
                }
            }
        }
        // Scaling to 0 hides the gap: there is no pod left to delete.
        let mut f = Loop::start(false);
        f.act(&press("drop"));
        f.kill(0);
        f.scale(0);
        f.run();
        assert_eq!((f.pods.len(), f.desired), (0, 0));
        // A resync tells the toy nothing.
        let mut f = Loop::start(false);
        f.act(&press("drop"));
        f.kill(0);
        f.resync();
        f.run();
        assert_eq!(f.pods.len(), 2);
    }

    #[test]
    fn the_slips_of_the_edge_question() {
        // The toy: 2 pods left, plus the 2 it heard of.
        assert_eq!(after_lost_delete(false), 2 + 2);
        // 5 is the level-triggered answer, and also 2 added to the 3
        // pods there were before the deletion.
        assert_eq!(after_lost_delete(true), 5);
        assert_eq!(3 + 2, after_lost_delete(true));
        // Had the toy heard the deletion, it too would reach 5.
        let mut f = Loop::start(false);
        f.kill(0);
        f.scale(5);
        f.run();
        assert_eq!(f.pods.len(), 5);
    }

    /// `ConvertCPUSharesToCgroupV2Value` of `opencontainers/cgroups` v0.0.7.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn runtime_weight(shares: u64) -> u64 {
        if shares <= 2 {
            return 1;
        }
        if shares >= 262_144 {
            return 10_000;
        }
        let l = (shares as f64).log2();
        let exponent = (l * l + 125.0 * l) / 612.0 - 7.0 / 34.0;
        10f64.powf(exponent).ceil() as u64
    }

    #[test]
    fn the_runtime_curves_the_container_weight() {
        assert_eq!(runtime_weight(1024), 100);
        assert_eq!(runtime_weight(4096), 303);
        // The pod's cgroup, by the kubelet's linear formula.
        assert_eq!(cpu_weight(1024), 39);
    }

    #[test]
    fn the_level_loop_converges_after_any_event() {
        for n in 0..=6 {
            let mut f = Loop::start(true);
            f.scale(n);
            f.run();
            assert_eq!(f.pods.len(), n as usize);
            // Scale-down deletes the newest.
            if n < 3 {
                assert_eq!(f.pods, (0..n).collect::<Vec<_>>());
            }
        }
        let mut f = Loop::start(true);
        f.act(&choose("mode", 1));
        assert!(!f.level);
        f.act(&set("replicas", 5.0));
        f.act(&press("step"));
        assert_eq!(f.pods.len(), 5);
        assert!(f.readout().ends_with('.'));
    }

    // Filter and Score.

    fn bind_twice(strategy: usize, rules: usize) -> (usize, usize) {
        let mut f = Score::new(&fig("k8s-score"));
        f.act(&choose("strategy", strategy));
        f.act(&choose("rules", rules));
        f.act(&hit("bind"));
        f.act(&hit("bind"));
        (f.bound[0].0, f.bound[1].0)
    }

    #[test]
    fn where_the_tasks_go() {
        let f = Score::new(&fig("k8s-score"));
        assert!(!f.reached("feasible=0") && !f.reached("packed=1"));
        assert!(f.reached("feasible=3"));
        // LeastAllocated spreads: cpu-2, then cpu-1.
        assert_eq!(bind_twice(0, 0), (2, 1));
        // MostAllocated and the ratio pack onto cpu-3.
        assert_eq!(bind_twice(1, 0), (3, 3));
        assert_eq!(bind_twice(2, 0), (3, 3));
        // With the GPU toleration, LeastAllocated fills gpu-1 first.
        assert_eq!(bind_twice(0, 1), (4, 4));
        // The packing goal.
        let mut f = Score::new(&fig("k8s-score"));
        f.act(&choose("strategy", 1));
        f.act(&hit("bind"));
        f.act(&hit("bind"));
        assert!(f.reached("packed=1"));
        assert!(f.readout().ends_with('.'));
    }

    #[test]
    fn no_tie_decides_what_the_text_claims() {
        // In every state the explanations name, the best total is unique.
        for (strategy, rules) in [(0, 0), (1, 0), (2, 0), (0, 1)] {
            let mut f = Score::new(&fig("k8s-score"));
            f.act(&choose("strategy", strategy));
            f.act(&choose("rules", rules));
            for _ in 0..2 {
                let v = f.verdict();
                let mut totals: Vec<i64> = v.scores.iter().flatten().map(|s| s.2).collect();
                totals.sort_unstable();
                let n = totals.len();
                assert!(n < 2 || totals[n - 1] > totals[n - 2], "{strategy} {rules}");
                f.act(&hit("bind"));
            }
        }
    }

    #[test]
    fn which_pods_no_node_takes() {
        // With no rules, more than 12 CPUs or more than 48 GiB fails
        // everywhere; 12 CPUs passes only cpu-2.
        for half in 1..=32 {
            for mem in 1..=64 {
                let mut f = Score::new(&fig("k8s-score"));
                f.act(&set("cpu", f64::from(half) / 2.0));
                f.act(&set("mem", f64::from(mem)));
                let none = f.reached("feasible=0");
                assert_eq!(none, half > 24 || mem > 48, "{half} {mem}");
            }
        }
        let mut f = Score::new(&fig("k8s-score"));
        f.act(&set("cpu", 12.0));
        assert!(f.reached("feasible=1"));
        assert_eq!(f.verdict().chosen, Some(2));
        // A nodeSelector for ams-a with more than 10 CPUs.
        let mut f = Score::new(&fig("k8s-score"));
        f.act(&choose("rules", 2));
        f.act(&set("cpu", 10.5));
        assert!(f.reached("feasible=0"));
        assert_eq!(
            f.message(),
            "0/5 nodes are available: 1 Insufficient cpu, 2 node(s) didn't match Pod's node affinity/selector, 2 node(s) had untolerated taint(s)."
        );
        // A failed bind leaves the pod pending, with the message.
        let mut f = Score::new(&fig("k8s-score"));
        f.act(&set("cpu", 16.0));
        f.act(&hit("bind"));
        assert!(f.bound.is_empty() && f.said.starts_with("Pending: 0/5"));
    }

    #[test]
    fn the_ratio_shape_is_the_utilisation() {
        for p in 0..=100 {
            assert_eq!(broken_linear(p), p);
        }
        assert_eq!(broken_linear(150), 100);
        assert_eq!(most_allocated(20, 10), 100);
        assert_eq!(least_allocated(20, 10), 0);
        // A balanced pod on a balanced node scores 75.
        assert_eq!(balanced([0, 0], [8, 8], [16, 16]), 75);
        // Unbalancing a node lowers it, balancing raises it.
        assert!(balanced([0, 0], [16, 0], [16, 16]) < 75);
        assert!(balanced([16, 0], [16, 16], [16, 16]) > 75);
    }

    // Requests, limits and eviction.

    #[test]
    fn classes_and_cgroups() {
        let nb = &TENANTS[1];
        let class_of = |s: usize| {
            let (r, l) = resources(nb, s);
            qos_class(r, l)
        };
        assert_eq!(class_of(0), Class::BestEffort);
        assert_eq!(class_of(1), Class::Burstable);
        assert_eq!(class_of(2), Class::Guaranteed);
        assert_eq!(class_of(3), Class::Burstable);
        assert_eq!(class_of(4), Class::Guaranteed);
        let (r, l) = resources(nb, 2);
        assert_eq!(
            cgroup_files(r, l),
            (157, "400000 100000".to_owned(), "8 GiB".to_owned())
        );
        let (r, l) = resources(nb, 1);
        assert_eq!(
            cgroup_files(r, l),
            (39, "max 100000".to_owned(), "max".to_owned())
        );
        assert_eq!(cgroup_files(None, None).0, 1);
        assert_eq!(oom_adj(Class::Burstable, 4 * GIB), 938);
        // Limits stay above use, so the model needs no OOM killer.
        for t in &TENANTS {
            assert!(t.limit[1] > t.uses && t.request[0] < t.limit[0] && t.request[1] < t.limit[1]);
        }
    }

    #[test]
    fn the_notebook_without_requests() {
        let mut f = Qos::new(&fig("k8s-qos"));
        assert!(!f.reached("notebook=Guaranteed&nbrequests=0"));
        f.act(&choose("res", 4));
        assert!(f.reached("notebook=Guaranteed&nbrequests=1"));
        f.act(&choose("res", 2));
        assert!(f.reached("notebook=Guaranteed&nbrequests=0"));
        // Only limits only does it.
        for s in 0..SETTINGS.len() {
            let mut g = Qos::new(&fig("k8s-qos"));
            g.act(&choose("res", s));
            assert_eq!(g.reached("notebook=Guaranteed&nbrequests=0"), s == 2);
        }
        f.act(&hit("pod-3"));
        assert_eq!(f.chosen, 3);
        f.act(&press("reset"));
        assert_eq!(f.chosen, 1);
    }

    #[test]
    fn the_eviction_order() {
        let mut f = Qos::new(&fig("k8s-qos"));
        assert_eq!(f.ranking(), vec![3, 1, 2, 0]);
        assert!(f.evictions().is_empty());
        assert_eq!(f.available(&[]), 20 * GIB);
        f.act(&set("outside", 32.0));
        assert_eq!(f.evictions(), vec![3]);
        assert_eq!(f.available(&[3]), 6 * GIB);
        f.act(&set("outside", 60.0));
        assert_eq!(f.evictions(), vec![3, 1, 2, 0]);
        assert!(f.reached("evicted=4"));
        // Whatever the pressure, the evictions are a prefix of the ranking.
        for g in 0..=60 {
            f.act(&set("outside", f64::from(g)));
            let gone = f.evictions();
            assert_eq!(gone[..], f.ranking()[..gone.len()]);
        }
        // By QoS class alone serving (BestEffort) would precede notebook.
        let start = Qos::new(&fig("k8s-qos"));
        assert_eq!(start.class(2), Class::BestEffort);
        assert_eq!(start.class(1), Class::Burstable);
        assert_eq!(start.class(0), Class::Guaranteed);
        assert!(f.readout().ends_with('.'));
    }

    // Gangs.

    fn steps(f: &mut Gang, n: usize) {
        for _ in 0..n {
            f.act(&press("step"));
        }
    }

    #[test]
    fn the_deadlock_and_its_cures() {
        let mut f = Gang::new(&fig("k8s-gang"));
        assert!(!f.reached("deadlock=1"));
        f.act(&choose("arrival", 1));
        steps(&mut f, 6);
        assert_eq!((f.sim.placed(0), f.sim.placed(1), f.sim.free()), (3, 3, 0));
        assert!(!f.reached("deadlock=1"));
        steps(&mut f, 2);
        assert!(f.reached("deadlock=1"));
        assert_eq!(f.sim.step, 8);
        assert!(f.readout().contains("deadlock"));
        // In turn, under the default scheduler: no deadlock.
        let mut g = Gang::new(&fig("k8s-gang"));
        steps(&mut g, 40);
        assert!(g.reached("done=1&deadlock=0"));
        // Gang scheduling, either arrival: no deadlock.
        for arrival in 0..2 {
            let mut g = Gang::new(&fig("k8s-gang"));
            g.act(&choose("scheduler", 1));
            g.act(&choose("arrival", arrival));
            steps(&mut g, 40);
            assert!(g.reached("done=1&deadlock=0"), "{arrival}");
        }
        // Gang, interleaved: A placed whole at step 7, B waits until A ends.
        let mut g = Gang::new(&fig("k8s-gang"));
        g.act(&choose("scheduler", 1));
        g.act(&choose("arrival", 1));
        steps(&mut g, 7);
        assert_eq!((g.sim.placed(0), g.sim.placed(1)), (4, 0));
        assert!(g.sim.running(0));
    }

    /// Every order of `counts` pods of each job.
    #[allow(clippy::needless_range_loop)]
    fn orders(counts: &mut Vec<usize>, prefix: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if counts.iter().all(|c| *c == 0) {
            out.push(prefix.clone());
            return;
        }
        for j in 0..counts.len() {
            if counts[j] > 0 {
                counts[j] -= 1;
                prefix.push(j);
                orders(counts, prefix, out);
                prefix.pop();
                counts[j] += 1;
            }
        }
    }

    #[test]
    fn ten_gpus_cannot_deadlock_three_jobs() {
        let mut all = Vec::new();
        orders(&mut vec![4, 4, 4], &mut Vec::new(), &mut all);
        assert_eq!(all.len(), 34_650);
        let mut nine = false;
        for order in &all {
            assert!(!Sim::new(10, 4, false, order.clone()).deadlocks());
            nine |= Sim::new(9, 4, false, order.clone()).deadlocks();
        }
        assert!(nine);
        for g in 1..10 {
            assert!(Sim::interleaved(g, 3, 4, false).deadlocks(), "{g}");
        }
        // Gang scheduling never deadlocks with room for one job.
        for g in 4..=12 {
            assert!(!Sim::interleaved(g, 3, 4, true).deadlocks(), "{g}");
        }
    }

    #[test]
    fn every_figure_draws_with_hits_and_labels() {
        let lp = Loop::new(&fig("k8s-loop")).draw();
        assert!(lp.contains(r#"data-hit="pod-0""#) && lp.contains(r#"data-hit="resync""#));
        assert!(lp.contains("API server and etcd") && lp.contains("queue: empty"));
        let sc = Score::new(&fig("k8s-score")).draw();
        assert!(sc.contains(r#"data-hit="bind""#) && sc.contains(r#"data-hit="reset""#));
        assert!(sc.contains("score 425, chosen") && sc.contains("struck by TaintToleration"));
        assert!(sc.contains("fit 40 + balance 75 + taints 300"));
        let mut q = Score::new(&fig("k8s-score"));
        q.act(&set("cpu", 2.0));
        q.act(&set("mem", 8.0));
        assert!(q.draw().contains("fit 53 + balance"));
        let qo = Qos::new(&fig("k8s-qos")).draw();
        assert!(qo.contains(r#"data-hit="pod-1""#));
        assert!(qo.contains("oom_score_adj 938") && qo.contains("oom_score_adj -997"));
        assert!(qo.contains("cpu.weight 157, cpu.max 400000 100000, memory.max 16 GiB"));
        let gg = Gang::new(&fig("k8s-gang")).draw();
        assert!(gg.contains("gpu-1") && gg.contains("sweep") && gg.contains("not yet"));
    }
}
