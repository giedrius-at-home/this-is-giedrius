//! Lesson 7: batch on Kubernetes: Kueue and Volcano.
//!
//! Its figures: one Job's way through Kueue's admission, with quota and an
//! admission check to set; a day of two ClusterQueues in a cohort that lend,
//! borrow and reclaim GPUs; a gang of pods against quota, topology-aware
//! admission and Volcano's gang; and Volcano's allocate action ordering
//! three teams' jobs by their dominant share.
//!
//! Pins: Kueue v0.21.0, Volcano v1.16.1, Kubernetes 1.37 (1.37.4). Read on
//! 9 and 10 December 2026. Kueue at tag `v0.21.0`: `apis/kueue/v1beta2`
//! (`clusterqueue_types.go`, `localqueue_types.go`,
//! `resourceflavor_types.go`, `workload_types.go`,
//! `workloadpriorityclass_types.go`, `admissioncheck_types.go`,
//! `fairsharing_types.go`, `cohort_types.go`), `pkg/features/kube_features.go`,
//! `pkg/cache/scheduler/resource_node.go`, `pkg/cache/queue/cluster_queue.go`,
//! `pkg/scheduler/scheduler.go`, `pkg/scheduler/preemption/preemption.go`,
//! `classical/` and `policy/`; the site's pages *Installation*, *Overview*,
//! *ClusterQueue*, *LocalQueue*, *ResourceFlavor*, *Cohort*, *Workload*,
//! *Admission Check*, *Preemption*, *Fair Sharing*, *Workload Priority
//! Class*, *All-or-nothing Scheduling*, *Topology Aware Scheduling*,
//! *Workload-Aware Scheduling* (dated 28 November 2026) and *Run a Job*.
//! Volcano at tag `v1.16.1`: `pkg/scheduler/util.go`,
//! `cmd/scheduler/app/options/options.go`, `pkg/scheduler/actions/allocate`,
//! `enqueue`, `backfill`, `reclaim`, the plugins `gang`, `drf`,
//! `proportion`, `capacity` and `priority`, `pkg/scheduler/api/queue_info.go`,
//! `staging/src/volcano.sh/apis/pkg/apis/scheduling/v1beta1/types.go` and
//! `labels.go`, `batch/v1alpha1/job.go`; the website's docs for v1.16.0
//! (*Installation*, *Queue*, *PodGroup*, *Actions*, the plugin pages and the
//! capacity plugin guide). The READMEs of SchedMD's slurm-operator at
//! `v1.3.0` and Nebius' Soperator at `5.0.0`. No cluster runs; the figures
//! run the rules named in their captions as models.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![batch()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "kq-admit" => Box::new(Admit::new(spec)),
        "kq-borrow" => Box::new(Borrow::new(spec)),
        "kq-fit" => Box::new(Fit::new(spec)),
        "kq-drf" => Box::new(Drf::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn batch() -> Lesson {
    let avail = available(1, [1, 8], [Some(6), None], [None, Some(4)]);
    let avail_no_borrow = available(1, [1, 8], [Some(6), None], [None, None]);
    let avail_open = available(1, [1, 8], [None, None], [None, None]);
    let plain = day(None, None, 0, false);
    let any = day(None, None, 2, false);
    let keep_four = day(Some(4), None, 0, false);
    let closed = day(Some(0), None, 0, false);
    let prep = share_text(final_session().share(1));
    Lesson::new("schedulers", "batch", "Batch on Kubernetes: Kueue and Volcano", 35)
        .summary("Put a queue, team quotas and gangs in front of Kubernetes with Kueue, follow a Job through quota reservation and admission checks, compute what a ClusterQueue may borrow and what reclaim takes back, run a gang through quota, topology and Volcano, predict Volcano's dominant-share order, and set both beside Slurm's queue.")
        .text(
            r##"
*GPUs in Kubernetes* ended with pods that ask for `nvidia.com/gpu` and a scheduler that places each one now or leaves it Pending. *Kubernetes: pods, the scheduler, the control loop* showed what that lacks for batch work: no queue in an order the site sets, no quota per team, no fair share, and no gang unless 1.37's gates are turned on. Sites add one of two projects. **Kueue** sits in front of the default scheduler: it keeps a Job suspended and lets it start only when its team's quota has room for all of it; kube-scheduler still places the pods. **Volcano** is a scheduler of its own: pods that name it are placed by it, with queues, gangs and shares of its own.

The pins: Kueue v0.21.0, its API `kueue.x-k8s.io/v1beta2`, its documentation and source at that tag; Volcano v1.16.1 and its source at that tag, with the website's documentation for v1.16.0, the newest version it has; Kubernetes 1.37 (1.37.4). No cluster runs here: every command and YAML is **not run**, the YAML was checked by hand against the API types at those tags, and the figures run the rules of the source, which their captions name, as models.

**Installing Kueue**, from its *Installation* page (**not run**):

```
kubectl apply --server-side -f https://github.com/kubernetes-sigs/kueue/releases/download/v0.21.0/manifests.yaml
kubectl wait deploy/kueue-controller-manager -nkueue-system --for=condition=available --timeout=5m
```

The page recommends Kubernetes 1.35 or newer. What it installs is one deployment, `kueue-controller-manager`, in `kueue-system`; Kueue's feature gates, named below with their stage and default from `kube_features.go`, are its flags.
"##,
        )
        .text(
            r##"
**Kueue's objects.** A **ResourceFlavor** names a kind of node by `nodeLabels` (with optional `nodeTaints`, `tolerations` and `topologyName`). A **ClusterQueue**, cluster-scoped, holds quota: for each flavor and resource a `nominalQuota`, and which namespaces may use it, `namespaceSelector` (left out, none may; `{}`, every one). A **LocalQueue** lives in a namespace and points at one ClusterQueue: it is the name users give. A **Workload** is Kueue's record of one job: its pod sets and their requests, its priority, its conditions. Vision's half of the lab's 16 A100s:

```yaml
apiVersion: kueue.x-k8s.io/v1beta2
kind: ResourceFlavor
metadata:
  name: a100
spec:
  nodeLabels:
    nvidia.com/gpu.product: NVIDIA-A100-SXM4-40GB
---
apiVersion: kueue.x-k8s.io/v1beta2
kind: ClusterQueue
metadata:
  name: vision
spec:
  cohortName: lab
  namespaceSelector:
    matchLabels:
      kubernetes.io/metadata.name: vision
  queueingStrategy: BestEffortFIFO
  resourceGroups:
  - coveredResources: ["cpu", "memory", "nvidia.com/gpu"]
    flavors:
    - name: a100
      resources:
      - name: cpu
        nominalQuota: 128
      - name: memory
        nominalQuota: 1Ti
      - name: nvidia.com/gpu
        nominalQuota: 8
---
apiVersion: kueue.x-k8s.io/v1beta2
kind: LocalQueue
metadata:
  namespace: vision
  name: training
spec:
  clusterQueue: vision
```

The flavor's label value is the GPU's name as the driver reports it through NVML, with spaces turned into dashes (`sanitise()` in the device plugin's `internal/lm/resource.go`), so it depends on the driver: check yours with `kubectl get nodes -L nvidia.com/gpu.product` (**not run**).

The rules, from the types and their webhook: `cohortName` joins ClusterQueues that lend to each other (the *ClusterQueue* page still writes `.spec.cohort`, a name v1beta2 does not have); `borrowingLimit` and `lendingLimit` are refused on a ClusterQueue without a cohort; `lendingLimit` may not be larger than `nominalQuota`; and every resource a flavor gives quota for must be in `coveredResources`.

A user submits an ordinary Job with one label, `kueue.x-k8s.io/queue-name`. *Run a Job*: "you do not need to create the Job in a suspended state": Kueue's webhook suspends it.

```yaml
apiVersion: batch/v1
kind: Job
metadata:
  namespace: vision
  name: finetune
  labels:
    kueue.x-k8s.io/queue-name: training
spec:
  parallelism: 4
  completions: 4
  template:
    spec:
      restartPolicy: Never
      containers:
      - name: train
        image: registry.example.eu/finetune:1.0
        resources:
          limits:
            nvidia.com/gpu: 1
```
"##,
        )
        .multi(
            "kqobjects",
            "With the objects above, tick every statement that holds.",
            &[
                "The Job `finetune` in namespace `vision`, labelled `kueue.x-k8s.io/queue-name: training`, is counted against the ClusterQueue `vision`'s quota.",
                "The Job must be created with `spec.suspend: true`, or its pods start before Kueue sees it.",
                "Leaving out `namespaceSelector` would let every namespace use the ClusterQueue.",
                "`lendingLimit: 10` on a resource with `nominalQuota: 8` is refused.",
                "A ClusterQueue without `cohortName` may set a `borrowingLimit`, which then has no effect.",
                "A flavor may give `nvidia.com/gpu` quota without `nvidia.com/gpu` in `coveredResources`.",
            ],
            &[0, 3],
            "The first and the fourth. The label names the LocalQueue `training` in the Job's namespace, which points at the ClusterQueue `vision`, whose selector admits that namespace. A lending limit above the quota it lends from is refused by the webhook: \"must be less than or equal to the nominalQuota\".
\nThe second is the tempting one, and *Run a Job* answers it: the webhook suspends a Job that carries the label. A missing `namespaceSelector` means no namespace, `{}` means every one. Limits without a cohort are refused, not ignored, and `coveredResources` must list every resource a flavor gives quota for.",
        )
        .hint("Follow the label: which LocalQueue, which ClusterQueue, which namespaces does it allow?")
        .text(
            r##"
**Admission, step by step.** From *Run a Job* and *Admission Check*. After `kubectl create -f finetune.yaml` (**not run**), the documentation's example Job shows these events, among its pod creations (`SuccessfulCreate`), in the page's order: `Suspended` "Job suspended"; `CreatedWorkload` "Created Workload: default/sample-job-sl4bm"; `Started` "Admitted by clusterQueue cluster-queue"; `Resumed` "Job resumed". In between, Kueue does two things:

1. **Quota reservation.** The scheduler finds a flavor for every pod set in which the whole Workload fits: all of it or nothing. The Workload gets the condition `QuotaReserved`.
2. **Admission checks.** A ClusterQueue may list checks (`admissionChecksStrategy.admissionChecks`, each with an optional `onFlavors`); an **AdmissionCheck** object names the controller that answers it (`controllerName`, for example `kueue.x-k8s.io/provisioning-request`, which asks the cluster autoscaler for nodes). Each check is `Pending`, `Ready`, `Retry` or `Rejected`. "Once a Workload has `QuotaReservation` condition set to `True`, and all of its AdmissionChecks are in `Ready` state the Workload will become `Admitted`." On `Retry` the quota is released and the Workload requeued, after `requeueAfterSeconds` if the controller set it; on `Rejected` the Workload is deactivated (`spec.active: false`) and its quota released.

Only when `Admitted` does Kueue unsuspend the Job; then the Job controller creates the pods and kube-scheduler places them. To watch (**not run**): `kubectl -n vision get localqueues` and `kubectl -n vision get workloads.kueue.x-k8s.io`, whose columns the page shows as `NAME QUEUE RESERVED IN ADMITTED AGE`.
"##,
        )
        .figure(
            fig("kq-admit"),
            "The Job `finetune` asks for 4 GPUs. The slider sets how many GPUs its ClusterQueue has free; the toggle has the ClusterQueue list one admission check; the pick sets what that check reports. Left, the steps from creation to pods, as *Admission Check* and *Run a Job* describe them: green done, amber where it stops. Right, the Workload's conditions, with the reasons `workload_types.go` defines. The model shows the state once Kueue has acted; with `Retry` that is the moment after the quota is released.",
        )
        .goal(
            "kqheld",
            "Bring the Workload to hold its 4 GPUs of quota without being admitted.",
            fig("kq-admit"),
            "reserved=1&admitted=0",
            "One way only: at least 4 GPUs free, the check listed, and the check reporting `Pending`. Quota is reserved first, and the Workload then waits for its checks with `Admitted` false, reason `UnsatisfiedAdmissionChecks`.
\nThe others: `Ready` admits; `Retry` releases the quota and requeues the Workload, and its next reservation starts the check again; `Rejected` deactivates it and releases the quota; with fewer than 4 free nothing is reserved (`Admitted` false, `NoReservation`), and a check has nothing to act on. Through all of it the Job stays suspended: no pod exists and no node is touched, yet the 4 GPUs of quota are no one else's. That is the cost of a ProvisioningRequest check while an autoscaler looks for nodes.",
        )
        .text(
            r##"
**Borrowing and lending in a cohort.** ClusterQueues with the same `cohortName` lend each other the quota they do not use. Two limits per resource bound it:

- `borrowingLimit`: at most this much above its own `nominalQuota`. Not set: as much as the cohort has.
- `lendingLimit`: at most this much of its quota is lent; the rest, `nominalQuota − lendingLimit`, is kept for it alone. Not set: all of it. (The type's comment calls it beta and enabled by default; *ClusterQueue* calls it stable since v0.17; `kube_features.go` at v0.21.0 has no gate for it.)

How much may a ClusterQueue still use? `resource_node.go`, for one resource: let `local` be `nominalQuota − lendingLimit` (0 without a lending limit). The cohort holds what its members lend, the sum of `nominalQuota − local`, and counts against it what each uses beyond its own `local`. Then

- free in the cohort = what it holds − what is counted;
- with a `borrowingLimit`, the ClusterQueue may draw at most `nominalQuota − local + borrowingLimit`, less what it already draws;
- available = (`local` − its usage, if positive) + the smaller of the two.

Mobility, the lab's other team, keeps 2 of its 8 GPUs and reclaims what it lent:

```yaml
apiVersion: kueue.x-k8s.io/v1beta2
kind: ClusterQueue
metadata:
  name: mobility
spec:
  cohortName: lab
  namespaceSelector:
    matchLabels:
      kubernetes.io/metadata.name: mobility
  resourceGroups:
  - coveredResources: ["cpu", "memory", "nvidia.com/gpu"]
    flavors:
    - name: a100
      resources:
      - name: cpu
        nominalQuota: 128
      - name: memory
        nominalQuota: 1Ti
      - name: nvidia.com/gpu
        nominalQuota: 8
        lendingLimit: 6
  preemption:
    reclaimWithinCohort: Any
```

It covers CPU and memory as well, because a pod is admitted only if every resource it asks for is covered: a ClusterQueue with GPUs alone leaves a pod that also asks for `cpu` waiting with "resource cpu unavailable in ClusterQueue" (`flavorassigner.go`). The arithmetic runs for each resource apart; the question below is about GPUs.
"##,
        )
        .number(
            "kqavail",
            "Cohort `lab`, one flavor: `mobility` and `vision` have `nominalQuota` 8 GPUs each. Mobility has `lendingLimit: 6` and uses 1 GPU. Vision has `borrowingLimit: 4` and uses 8. How many more GPUs can vision's next workload get now?",
            f64::from(avail),
            "GPUs",
            &format!(
                "{avail}. Mobility keeps 8 − 6 = 2 for itself, so the cohort holds 6 + 8 = 14. Mobility's 1 GPU is within its own 2 and counts 0 against the cohort; vision's 8 count 8: 6 are free in the cohort. Vision's `borrowingLimit` lets it draw at most 8 + 4 = 12, and it draws 8: 4 more. The smaller is {avail}, and vision has no kept quota of its own left over.
\nWithout the borrowing limit, the cohort's {avail_no_borrow}. If you said {avail_open}, you took 16 − 9 and dropped both limits: the GPU mobility keeps unused is not vision's to have."
            ),
        )
        .hint("First what the cohort can give, then what vision's borrowing limit lets it take; the smaller wins.")
        .text(
            r##"
**Who goes first.** Inside a ClusterQueue, Workloads wait by priority, then creation time (`cluster_queue.go`). With `queueingStrategy: StrictFIFO` a head that does not fit blocks all behind it; with `BestEffortFIFO`, the default, it is set aside as inadmissible until something changes, such as a workload ending, and the next one is tried. Each scheduling cycle takes the head of every ClusterQueue and orders those heads (`scheduler.go`): one that already holds a quota reservation first; then those that fit without borrowing before those that would borrow; then the higher priority (`PrioritySortingWithinCohort`, Beta, on); then the earlier creation. Each is admitted if it still fits after those before it.

**Taking back what was lent** (`spec.preemption`), from `preemption.go`, `classical/` and `policy/`:

- `reclaimWithinCohort`: `Never` (default), `LowerPriority` or `Any`: may this ClusterQueue evict other ClusterQueues' workloads to get back what they borrowed? Only for a workload that fits within its own ClusterQueue's nominal quota, and only from a ClusterQueue that is above its own. `LowerPriority` means strictly lower.
- `borrowWithinCohort`: `policy` `Never` (default) or `LowerPriority`, with `maxPriorityThreshold`: may it preempt while it would itself borrow? A validation rule refuses it unless `reclaimWithinCohort` is set to something other than `Never`.
- `withinClusterQueue`: `Never` (default), `LowerPriority` or `LowerOrNewerEqualPriority`, among its own workloads.

The victims, in order: workloads already being evicted; those of other ClusterQueues before its own; the lower priority; the most recently admitted. Kueue adds them until the preemptor fits, then puts each back, from the second-last down, if the preemptor still fits without it; a victim's ClusterQueue must still be above its nominal quota when it is taken. The preemptor waits for its victims to end and is admitted in a later cycle. A preempted Workload goes back to its queue under its creation time and starts again from nothing: Kueue keeps no checkpoint.
"##,
        )
        .figure(
            fig("kq-borrow"),
            "One day of the cohort `lab`: 16 GPUs in one flavor, `mobility` and `vision` with `nominalQuota` 8 each, both `BestEffortFIFO`. Vision's four jobs (V) come at hours 0 to 2, mobility's two (M) at 3 and 4; each bar's number is its GPUs. The sliders set mobility's `lendingLimit` and vision's `borrowingLimit` (9 means not set); the pick sets `reclaimWithinCohort` on both; the toggle gives mobility's jobs a higher WorkloadPriorityClass than vision's. Every hour the model ends jobs, adds arrivals, then runs cycles until nothing changes: each takes the head of each queue, orders them as `scheduler.go` does, and admits the first that fits by the arithmetic of `resource_node.go`; a head that does not fit waits for the next hour. Reclaim follows the rules above. Simplifications: hours, not seconds; a preemptor starts in the hour of its preemption; GPUs only.",
        )
        .goal(
            "kqkeep",
            "Keep `reclaimWithinCohort` at `Never` and make both of mobility's jobs start in the hour they arrive.",
            fig("kq-borrow"),
            "mwait=0&policy=0",
            &format!(
                "Hold vision to at most 1 borrowed GPU: `lendingLimit` 0 or 1 on mobility, or `borrowingLimit` 0 or 1 on vision; either alone is enough. Then V3 (4 GPUs) and V4 (2) cannot borrow, vision stays at its own 8, and mobility's 8 are free when M1 and M2 come. The price is vision's: V3 and V4 wait for V1 and V2 to free vision's own quota, and the day ends at hour {} instead of {}.
\nA `lendingLimit` of 4 keeps 4 GPUs: M1 starts at once and M2 still waits {} h. With no limits mobility waits {} h in all, 2 for each job, until V2 and V3 end. Without preemption, a guarantee is quota that is never lent.",
                closed.last_end,
                plain.last_end,
                keep_four.waits[1],
                plain.waits[0] + plain.waits[1],
            ),
        )
        .number(
            "kqreclaim",
            "Now set `reclaimWithinCohort` to `Any`, both sliders to 9 (not set), and leave the toggle off. How many GPUs of vision's running jobs does mobility reclaim over the day?",
            f64::from(any.reclaimed),
            "GPUs",
            &format!(
                "{}. At hour 3 vision uses 14 and 2 are free. M1 needs 4, fits within mobility's own 8, and vision is above its 8, so Kueue looks for victims: the most recently admitted is V4 (2 GPUs, hour 2), and without it 4 are free: enough. At hour 4, M2 brings mobility to 8, still within its nominal quota, and vision uses 12: V3 (4 GPUs, hour 1) goes. 2 + 4 = {}. Both of mobility's jobs start in the hour they arrive; V3 starts again at hour 5, within vision's own quota once V2 ends, V4 at hour 7, and the day ends at hour {}.
\nIf you said 8, two of M1's four GPUs were already idle. If you thought of `LowerPriority`: with equal priorities it takes nothing, since lower means strictly lower; turn the toggle on and it takes the same {}.",
                any.reclaimed,
                any.reclaimed,
                any.last_end,
                day(None, None, 1, true).reclaimed,
            ),
        )
        .with(fig("kq-borrow"))
        .hint("Victims are taken newest first, and only until the preemptor fits.")
        .text(
            r##"
**Shares and priorities.** With **fair sharing** turned on in Kueue's `Configuration` (`config.kueue.x-k8s.io/v1beta2`, under `fairSharing`), a ClusterQueue's share is its dominant resource usage above its nominal quota, relative to what the cohort can lend, divided by `.spec.fairSharing.weight` (default 1; 0 means always last). Admission then prefers workloads that do not borrow, then the lower share, the higher priority, the earlier creation; preemption takes from the higher share by the `preemptionStrategies` `LessThanOrEqualToFinalShare` and `LessThanInitialShare`, in the supported combinations. `borrowWithinCohort` applies only to the classic preemption above.

**Priority** is a WorkloadPriorityClass, given by the label `kueue.x-k8s.io/priority-class` (it may be changed at any time: `constants.go` keeps it "always mutable because it might be useful for the preemption"); without the label Kueue takes the pod's PriorityClass, the cluster's default one, or the default value:

```yaml
apiVersion: kueue.x-k8s.io/v1beta2
kind: WorkloadPriorityClass
metadata:
  name: deadline
value: 10000
description: "Runs for a paper deadline"
```

**Quota is not placement.** *All-or-nothing Scheduling*: quota is reserved for all of a Workload's pod sets at once, but "reserving aggregate quota alone does not guarantee that Pods can actually schedule". **Topology Aware Scheduling** (`TopologyAwareScheduling`, Beta, on since v0.14) counts each node's free capacity and admits only if every pod fits (per node even when the Topology has no hostname level, because `TASNodeFeasibilityForAllLevels` is Beta and on since v0.20); it needs a `Topology` object and a ResourceFlavor that names it in `topologyName`, and in a ClusterQueue whose flavors all have one, a Job without annotations gets it "with unconstrained placement". `waitForPodsReady` is the other tool: a timeout after which a Workload whose pods are not all ready is evicted, its quota released and itself requeued with a back-off; with `blockAdmission` workloads are admitted one at a time.

**Kueue and 1.37's gangs.** *Workload-Aware Scheduling* says "Kueue does not read `spec.scheduling`", and lists what to avoid with Kubernetes 1.37 and Kueue 0.21: a gang policy together with partial admission (`kueue.x-k8s.io/job-min-parallelism`); topology constraints from both unless they use the same key; partial scale-up of elastic Jobs where `WorkloadWithJob` is on; and `spec.template.spec.schedulingGroup`. Other gates at v0.21.0: `PartialAdmission`, `FlavorFungibility` and `MultiKueue` Beta and on; `ConcurrentAdmission` Alpha and off.
"##,
        )
        .text(
            r##"
**Volcano.** Installing, from its *Installation* page in the website's v1.16.0 docs, the newest it has for the v1.16.1 pin (**not run**):

```
helm repo add volcano-sh https://volcano-sh.github.io/helm-charts
helm repo update
helm install volcano volcano-sh/volcano -n volcano-system --create-namespace
```

As written it installs the chart's newest version; Helm's `--version` would hold it at 1.16.1 (my addition). The page then shows three deployments in `volcano-system`: `volcano-admission`, `volcano-controllers` and `volcano-scheduler`. The scheduler takes the pods whose `schedulerName` is `volcano` (its flag `--scheduler-name`, default `volcano`, in `options.go`) and runs a session every `--schedule-period`, 1 s by default. A session takes a snapshot and runs the configured actions in order, each consulting plugins in tiers. The configuration built into `util.go`:

```
actions: "enqueue, allocate, backfill"
tiers:
- plugins:
  - name: priority
  - name: gang
  - name: conformance
- plugins:
  - name: overcommit
  - name: drf
  - name: predicates
  - name: proportion
  - name: nodeorder
```

The Helm chart's configuration adds `binpack` and sets `enablePreemptable: false` on `gang` and `drf`. `preempt` and `reclaim` are actions a site adds.

**Its objects** (`scheduling.volcano.sh/v1beta1`): a **Queue**, cluster-scoped, with `weight` (1 to 65535, default 1), `capability` (a ceiling), `reclaimable`, `guarantee`, `deserved`, `parent` and `priority`; a **PodGroup**, with `minMember`, `minResources`, `queue` (default `default`) and `priorityClassName`, in phase `Pending`, `Inqueue`, `Running`, `Unknown` or `Completed`. A **Volcano Job** (`batch.volcano.sh/v1alpha1`) makes the PodGroup and the pods:

```yaml
apiVersion: scheduling.volcano.sh/v1beta1
kind: Queue
metadata:
  name: vision
spec:
  weight: 1
  capability:
    nvidia.com/gpu: 12
---
apiVersion: batch.volcano.sh/v1alpha1
kind: Job
metadata:
  namespace: vision
  name: finetune
spec:
  schedulerName: volcano
  queue: vision
  minAvailable: 4
  tasks:
  - name: worker
    replicas: 4
    template:
      spec:
        restartPolicy: Never
        containers:
        - name: train
          image: registry.example.eu/finetune:1.0
          resources:
            limits:
              nvidia.com/gpu: 1
```

`Queue.md`: "deserved field is only used by capacity plugin", and `weight` only by `proportion`. Leaving `reclaimable` out means true: `Queue.md` says "The default value is `true`", and so does the source (`queue_info.go`); only the *Actions* page says it "must be set to true" for `reclaim`.
"##,
        )
        .multi(
            "kqvolcano",
            "Tick every statement that holds for Volcano v1.16.1 as installed above, and for Kueue v0.21.0.",
            &[
                "Volcano schedules a pod only if the pod's `schedulerName` is `volcano`, its default `--scheduler-name`.",
                "A Queue without a `reclaimable` field never has resources reclaimed from it.",
                "The configuration built into the scheduler runs the actions `enqueue`, `allocate` and `backfill`.",
                "A Volcano Job with `minAvailable: 4` whose 4 workers find room for only 3 gets 3 pods bound while it waits for the 4th.",
                "A Queue's `weight` is read by the `proportion` plugin, its `deserved` by the `capacity` plugin.",
                "Kueue reads a Job's `spec.scheduling` gang policy and admits it by its `minCount`.",
            ],
            &[0, 2, 4],
            "The first, third and fifth. The scheduler handles only its own pods; the default actions are those three; `Queue.md` gives `weight` to `proportion` and `deserved` to `capacity`.
\nThe second has the default backwards: an unset `reclaimable` reads as true in the source, whatever the *Actions* page says. The fourth is what gang scheduling prevents, as the next figure shows: binding 3 of 4 is the partial placement it refuses. The sixth is in Kueue's own words: it \"does not read `spec.scheduling`\"; its all-or-nothing is quota for the whole Workload.",
        )
        .hint("Defaults: of the scheduler's name, of its actions, of `reclaimable`.")
        .figure(
            fig("kq-fit"),
            "A training job of 8 GPUs in all, as pods of the size you pick, and three nodes with 4 GPUs each, of which 4, 3 and 1 are free (the rest hold sweep trials). The quota has 8 GPUs free. **Who decides**: Kueue with quota only, where kube-scheduler then binds the pods it can; Kueue with Topology Aware Scheduling, which admits only if every pod has a node; or Volcano with `minAvailable` equal to the pods, whose allocate action commits only a whole gang. The toggle turns on Kueue's `waitForPodsReady`. Green: GPUs of a job that trains; amber: GPUs held by a job that cannot. The model places pods on the first node with room, which for pods of one size reaches the most there are.",
        )
        .goal(
            "kqgang",
            "With pods of 2 GPUs, make sure no GPU is held by a job that cannot train.",
            fig("kq-fit"),
            "size=2&idle=0",
            "Kueue with TAS, or Volcano. 8 GPUs are free, so quota alone admits; but the nodes have 4, 3 and 1 free, and pods of 2 fit 2 + 1 + 0 = 3 of the 4. Kueue without TAS admits on the sum, the Job resumes, kube-scheduler binds 3 pods and the 4th stays Pending: 6 GPUs held, and nothing trains. `waitForPodsReady` only bounds this: at its timeout Kueue evicts the Workload, releases the quota and requeues it, and the next admission holds the same 6 again.
\nTAS counts each node's free GPUs before it reserves: no placement, no admission, and the GPUs stay free for others. Volcano places the tasks in a statement and commits it only when `minAvailable` is met: 3 of 4 is discarded. Both wait until one more GPU frees on `gpu-2` or `gpu-3`, enough for a fourth pod of 2. With 1-GPU pods all three run the job; with one 8-GPU pod, no node can hold it, and quota-only Kueue keeps 8 GPUs of quota for a pod that never binds.",
        )
        .text(
            r##"
**Volcano's session.** `enqueue` moves a PodGroup from `Pending` to `Inqueue` when its `minResources` is unset or the plugins find room for it; only then are its pods created. `allocate` takes queues in order (by share, from `proportion`), and in each the jobs in order, consulting the tiers: `priority` first, then `gang`, whose order puts jobs that are not yet ready (fewer than `minAvailable` placed) before those that are, then `drf`; equal on all, the earlier creation goes first. A queue at or above its deserved share is passed over. For a job it places tasks in a **statement** until the job is ready, commits the statement only if it is, discards it if not, and puts the job back while tasks remain; a job that fails is not taken again in that session. `backfill`, despite the name, places only pods that ask for no resources: it plans nothing ahead.

**drf**, from `drf.go`: a job's **dominant share** is the largest, over resources, of what it holds divided by the cluster's total. The lower share goes first, so a team that holds little of the scarce resource is served before one that holds much. **proportion** gives each queue a deserved share: the cluster divided by weight, capped by the queue's `capability` and by what it asks for, the rest divided again among the others, never below `guarantee`. **reclaim**, where a site adds it, takes from queues above their deserved share for a queue below its own.
"##,
        )
        .figure(
            fig("kq-drf"),
            "Volcano's `allocate` in one queue on a pool of 96 CPUs and 8 GPUs. Three teams' jobs, each with `minAvailable: 1`, created in the order sweep, prep, tune. Sweep's tasks ask for 4 CPUs and 1 GPU (8 tasks), prep's for 8 CPUs and no GPU (12), tune's for 8 CPUs and 2 GPUs (3). Each press takes the job that the order puts first: not yet ready before ready (`gang`), then the lower dominant share (`drf`), then the earlier creation; that job gets one task, or, if its next task does not fit, it is left out for the rest of the session. Pick who you think goes next before each press. Left out: nodes (one pool), priority (all equal) and `proportion` (one queue).",
        )
        .goal(
            "kqdrf",
            "Predict the next job three times in a row.",
            fig("kq-drf"),
            "run=3",
            "The order, press by press: sweep, prep, tune (each first because no job is ready yet, in creation order), then prep (0.083), sweep (0.125), prep (0.167), sweep at a three-way tie at 0.250 (created first), prep (0.250 against sweep's 0.375), tune (0.250), prep, sweep, prep. Then all three are at 0.500: sweep is taken and its next task finds no GPU, so it is out; prep (0.500, created before tune) gets one; tune's next task finds no GPU; prep takes CPUs until they run out.
\nTwo rules make it predictable: the lowest dominant share, and the earlier creation on a tie. The GPU is the dominant resource of sweep and tune, the CPU of prep.",
        )
        .number(
            "kqshare",
            "When that session ends, what is prep's dominant share? Answer to three decimals.",
            (f64::from(final_session().share(1)) / f64::from(SHARE_SCALE) * 1000.0).round() / 1000.0,
            "",
            &format!(
                "{prep}. Prep ends with 8 tasks of 8 CPUs: 64 of 96 CPUs, and no GPU, so its dominant share is 64 ÷ 96. Sweep ends with 4 tasks (16 CPUs, 4 GPUs: 0.5) and tune with 2 (16 CPUs, 4 GPUs: 0.5), and 16 + 64 + 16 = 96: the CPUs are all taken. If you said 1.000, you gave prep all 12 tasks: there was room for 8."
            ),
        )
        .with(fig("kq-drf"))
        .hint("Count prep's tasks when the CPUs run out: 96 less what sweep and tune hold.")
        .text(
            r##"
**Slurm, Kueue and Volcano, side by side.**

1. **Where the queue is.** Slurm: slurmctld's queue holds every job. Kueue: Workloads wait in ClusterQueues while their Jobs stay suspended; once admitted, kube-scheduler places the pods. Volcano: PodGroups wait in Queues, and its scheduler binds the pods itself.
2. **Order.** Slurm: multifactor priority, with fair share where the site weights it; under Fair Tree a user's factor is its rank among all user associations. Kueue: priority, then creation time, in a ClusterQueue; across a cohort, not borrowing first; with fair sharing, the lower weighted share of what is borrowed. Volcano: its tiers of plugins, here priority, gang, the dominant share of `drf`, then creation.
3. **Limits per team.** Slurm: associations and QOS. Kueue: `nominalQuota`, `borrowingLimit`, `lendingLimit` in a cohort. Volcano: a queue's `capability`, its deserved share from `weight`, its `guarantee`.
4. **Gangs.** Slurm: a job's allocation is whole by construction. Kueue: quota for the whole Workload; per node only with TAS; `waitForPodsReady` as a timeout. Volcano: `minAvailable`, a statement committed whole.
5. **Reservations and backfill.** Slurm's backfill reserves nodes for the expected start of every job it tests and cannot start now (conservative by default; `bf_job_part_count_reserve=1` makes it EASY), planned from time limits. Neither Kueue nor Volcano computes a start time from time limits, so neither gives a waiting job a reservation at a time in the future (my reading of their source at the pins). What they have is holding now: in Kueue, a `StrictFIFO` head that blocks its queue and, within a cycle, quota kept for a workload that needs preemption but finds no victims, "so that lower-priority workloads in another Cohort cannot admit before us" (`scheduler.go`); in Volcano, the optional `sla` plugin, which after a job's `sla-waiting-time` lets it be enqueued at once and pipelined onto resources being released ("cluster should reserve resources for it"). Volcano's `backfill` places pods without requests; Kueue's `kueue.x-k8s.io/max-exec-time-seconds` label only deactivates a Workload that runs too long.
6. **Taking back.** Kueue: `reclaimWithinCohort`, `borrowWithinCohort`, `withinClusterQueue`, all `Never` by default. Volcano: the `preempt` and `reclaim` actions, not in the built-in configuration.
7. **What it costs to run.** Kueue: one controller manager; kube-scheduler stays as it is. Volcano: three deployments, and every pod it should place must name it; my inference: a cluster then has two schedulers binding to the same nodes, each learning the other's choices only once they are bound. Slurm itself can run on Kubernetes too: SchedMD's slurm-operator (v1.3.0) "enables the best of both workload managers, unified on Kubernetes", and Nebius' Soperator (5.0.0) "turns a `SlurmCluster` custom resource into a working Slurm cluster".
"##,
        )
        .multi(
            "kqslurm",
            "Tick every statement that holds.",
            &[
                "Kueue, like Slurm's default backfill, gives a waiting job a reservation at its expected start.",
                "Volcano's `backfill` action places pods that ask for no resources; it does not fit jobs in front of reservations.",
                "Under Kueue a Job's pods are still placed by kube-scheduler; Kueue decides when the Job may start, and in which flavor.",
                "Volcano's built-in configuration preempts lower-priority jobs to make room for a higher one.",
                "Slurm's Fair Tree factor is a rank among user associations; Volcano's `drf` orders jobs by their dominant share of the cluster.",
                "A ClusterQueue with `reclaimWithinCohort: Never` gets its lent GPUs back at once when its own job arrives.",
            ],
            &[1, 2, 4],
            "The second, third and fifth. Volcano's `backfill` is for pods without requests; Kueue only unsuspends, and kube-scheduler binds; Fair Tree ranks and `drf` divides.
\nThe first is the tempting one: neither Kueue nor Volcano plans ahead from time limits, so neither can promise a big job a start time; what either holds for a waiting job, it holds now. The fourth: `preempt` is not among the built-in actions. The sixth: under `Never` lent GPUs come back only as the borrowers' jobs end, which is what the day in the figure showed.",
        )
        .hint("Which of the three plans a start in the future?")
        .text(
            "**What you can do now**

- Install Kueue and write a ResourceFlavor, a ClusterQueue, a LocalQueue and a Job that uses them.
- Follow a Workload through quota reservation and admission checks, and say what `Pending`, `Ready`, `Retry` and `Rejected` do to it.
- Compute what a ClusterQueue may still use in a cohort with borrowing and lending limits.
- Set `reclaimWithinCohort` and the limits for a team that needs its GPUs at once, and count what reclaim takes back.
- Say why quota is not placement, and keep a gang from holding GPUs it cannot use, with TAS or with Volcano.
- Install Volcano, write a Queue and a Volcano Job, and predict its `drf` order.
- Set Slurm's queue, fair share and backfill beside Kueue's and Volcano's, and say what neither of them reserves.

Next: the software a job runs.",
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

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: u32) -> bool {
    want.parse::<u32>().is_ok_and(|w| w == have)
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

// Admission.

/// The GPUs the Job asks for.
const ASK: u32 = 4;
const CHECK_STATES: [&str; 4] = ["Pending", "Ready", "Retry", "Rejected"];
const STEPS: [&str; 7] = [
    "Job created",
    "Job suspended",
    "Workload created",
    "Quota reserved",
    "Admission checks",
    "Admitted",
    "Job resumed, pods",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Not enough free quota: nothing reserved.
    NoQuota,
    /// Quota reserved, a check still `Pending`.
    Reserved,
    Admitted,
    /// A check said `Retry`: the quota is released and the Workload requeued.
    Released,
    /// A check said `Rejected`: the Workload is deactivated.
    Deactivated,
}

pub struct Admit {
    free: u32,
    check: bool,
    state: usize,
}

impl Admit {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            free: 8,
            check: false,
            state: 0,
        }
    }

    fn stage(&self) -> Stage {
        if self.free < ASK {
            return Stage::NoQuota;
        }
        if !self.check {
            return Stage::Admitted;
        }
        match self.state {
            1 => Stage::Admitted,
            2 => Stage::Released,
            3 => Stage::Deactivated,
            _ => Stage::Reserved,
        }
    }

    fn reserved(&self) -> bool {
        matches!(self.stage(), Stage::Reserved | Stage::Admitted)
    }

    fn admitted(&self) -> bool {
        self.stage() == Stage::Admitted
    }

    /// Each step's state: its word, and whether it is done (`Some(true)`),
    /// where it stops (`Some(false)`) or not reached (`None`).
    fn steps(&self) -> [(String, Option<bool>); 7] {
        let mut out: [(String, Option<bool>); 7] = Default::default();
        for (k, slot) in out.iter_mut().enumerate().take(3) {
            *slot = (
                if k == 1 { "suspend: true" } else { "done" }.to_owned(),
                Some(true),
            );
        }
        match self.stage() {
            Stage::NoQuota => {
                out[3] = (
                    format!("waits: {} of {ASK} GPUs free", self.free),
                    Some(false),
                );
            }
            Stage::Reserved => {
                out[3] = (format!("{ASK} GPUs"), Some(true));
                out[4] = ("Pending".to_owned(), Some(false));
            }
            Stage::Admitted => {
                out[3] = (format!("{ASK} GPUs"), Some(true));
                out[4] = (
                    if self.check { "Ready" } else { "none listed" }.to_owned(),
                    Some(true),
                );
                out[5] = ("done".to_owned(), Some(true));
                out[6] = ("suspend: false".to_owned(), Some(true));
            }
            Stage::Released => {
                out[3] = ("released again".to_owned(), Some(false));
                out[4] = ("Retry: requeued".to_owned(), Some(false));
            }
            Stage::Deactivated => {
                out[3] = ("released again".to_owned(), Some(false));
                out[4] = ("Rejected".to_owned(), Some(false));
            }
        }
        out
    }

    fn story(&self) -> &'static str {
        match self.stage() {
            Stage::NoQuota => {
                "The Workload waits in its ClusterQueue: Kueue reserves all 4 GPUs or none. The Job stays suspended and no pod exists."
            }
            Stage::Reserved => {
                "Quota is reserved and the check is Pending: the 4 GPUs are counted as used, yet the Job stays suspended until every check is Ready."
            }
            Stage::Admitted => {
                "Admitted: Kueue unsuspends the Job, the Job controller creates 4 pods, and kube-scheduler places them."
            }
            Stage::Released => {
                "Retry: Kueue released the quota and requeued the Workload; when it is reserved again the check starts over."
            }
            Stage::Deactivated => {
                "Rejected: the Workload is deactivated (spec.active: false) and its quota released; it stays so until someone reactivates it."
            }
        }
    }
}

impl Figure for Admit {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((4.0, 12.0), "lf-small lf-bold", "Job finetune: 4 GPUs");
        svg.text(
            (396.0, 12.0),
            "lf-end lf-small lf-muted",
            &format!("ClusterQueue: {} of 8 GPUs free", self.free),
        );
        for (k, (word, state)) in self.steps().iter().enumerate() {
            let y = 22.0 + 24.0 * k as f64;
            let class = match state {
                Some(true) => "lf-fill-good",
                Some(false) => "lf-fill-warn",
                None => "lf-box",
            };
            svg.rect((4.0, y, 214.0, 20.0), 3.0, class);
            svg.text((10.0, y + 14.0), "lf-tiny lf-bold", STEPS[k]);
            svg.text(
                (212.0, y + 14.0),
                "lf-end lf-tiny",
                if word.is_empty() { "not reached" } else { word },
            );
        }
        let stage = self.stage();
        let lines = [
            "Workload conditions".to_owned(),
            format!(
                "QuotaReserved: {}",
                if self.reserved() { "True" } else { "False" }
            ),
            format!(
                "Admitted: {}",
                if self.admitted() { "True" } else { "False" }
            ),
            match stage {
                Stage::Admitted => String::new(),
                Stage::Reserved => "  UnsatisfiedAdmissionChecks".to_owned(),
                _ => "  NoReservation".to_owned(),
            },
            format!(
                "spec.active: {}",
                if stage == Stage::Deactivated {
                    "false"
                } else {
                    "true"
                }
            ),
            format!(
                "check: {}",
                if self.check {
                    CHECK_STATES[self.state]
                } else {
                    "none listed"
                }
            ),
            format!("quota held: {} GPUs", if self.reserved() { ASK } else { 0 }),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text(
                (228.0, 34.0 + 18.0 * k as f64),
                if k == 0 {
                    "lf-small lf-bold"
                } else {
                    "lf-tiny lf-mono"
                },
                line,
            );
        }
        for (k, line) in wrap(self.story(), 64).iter().take(3).enumerate() {
            svg.text((4.0, 222.0 + 14.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "free",
                "Free GPUs in the ClusterQueue",
                (0.0, 8.0, 1.0),
                f64::from(self.free),
                format!("{} GPUs", self.free),
            ),
            toggle(
                "check",
                "The ClusterQueue lists an admission check",
                self.check,
            ),
            pick("state", "The check reports", &CHECK_STATES, self.state),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("free") {
            self.free = stop(v, 0, 8);
        }
        if action.pressed() == Some("check") {
            self.check = !self.check;
        }
        if let Some(i) = action.picked("state") {
            self.state = i.min(CHECK_STATES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {} of 8 GPUs free and {}, the Workload {}.",
            self.free,
            if self.check {
                format!("a check reporting {}", CHECK_STATES[self.state])
            } else {
                "no admission check".to_owned()
            },
            match self.stage() {
                Stage::NoQuota => "waits without a quota reservation, its Job suspended",
                Stage::Reserved => "holds 4 GPUs of quota but is not admitted, its Job suspended",
                Stage::Admitted => "is admitted and its Job's 4 pods are created",
                Stage::Released => "has released its quota and is requeued",
                Stage::Deactivated => "is deactivated and holds no quota",
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "reserved" => flag(want, self.reserved()),
            "admitted" => flag(want, self.admitted()),
            _ => false,
        })
    }
}

// Borrowing, lending and reclaim in a cohort.

/// A job of the day: its ClusterQueue (0 mobility, 1 vision), GPUs,
/// arrival hour and hours of run.
#[derive(Clone, Copy, Debug)]
struct Job {
    name: &'static str,
    cq: usize,
    gpus: u32,
    arrive: u32,
    hours: u32,
}

const JOBS: [Job; 6] = [
    Job {
        name: "V1",
        cq: 1,
        gpus: 4,
        arrive: 0,
        hours: 10,
    },
    Job {
        name: "V2",
        cq: 1,
        gpus: 4,
        arrive: 0,
        hours: 5,
    },
    Job {
        name: "V3",
        cq: 1,
        gpus: 4,
        arrive: 1,
        hours: 5,
    },
    Job {
        name: "V4",
        cq: 1,
        gpus: 2,
        arrive: 2,
        hours: 8,
    },
    Job {
        name: "M1",
        cq: 0,
        gpus: 4,
        arrive: 3,
        hours: 4,
    },
    Job {
        name: "M2",
        cq: 0,
        gpus: 4,
        arrive: 4,
        hours: 4,
    },
];
const NOMINAL: [u32; 2] = [8, 8];
const POLICIES: [&str; 3] = ["Never", "LowerPriority", "Any"];
/// The slider stop that means "not set".
const UNSET: u32 = 9;
const HORIZON: u32 = 24;
const AXIS_HOURS: u32 = 20;

/// The quota a ClusterQueue keeps for itself: `nominalQuota −
/// lendingLimit`, or 0 without a lending limit (`resource_node.go`).
fn kept(c: usize, lend: [Option<u32>; 2]) -> i64 {
    lend[c].map_or(0, |l| i64::from(NOMINAL[c]) - i64::from(l.min(NOMINAL[c])))
}

/// GPUs ClusterQueue `c` may still use, by `available()` in
/// `resource_node.go`: its own kept quota left, plus what the cohort can
/// give, capped by its borrowing limit.
fn available(c: usize, usage: [u32; 2], lend: [Option<u32>; 2], borrow: [Option<u32>; 2]) -> u32 {
    let holds: i64 = (0..2).map(|k| i64::from(NOMINAL[k]) - kept(k, lend)).sum();
    let counted: i64 = (0..2)
        .map(|k| (i64::from(usage[k]) - kept(k, lend)).max(0))
        .sum();
    let mut cohort = holds - counted;
    if let Some(b) = borrow[c] {
        let draws = (i64::from(usage[c]) - kept(c, lend)).max(0);
        let cap = i64::from(NOMINAL[c]) - kept(c, lend) - draws + i64::from(b);
        cohort = cohort.min(cap);
    }
    let own = (kept(c, lend) - i64::from(usage[c])).max(0);
    u32::try_from((own + cohort.max(0)).max(0)).unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Run {
    Future,
    Pending,
    Running,
    Done,
}

/// A stretch a job ran: from, to, and whether it was cut by preemption.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bar {
    job: usize,
    from: u32,
    to: u32,
    cut: bool,
}

#[derive(Clone, Debug)]
struct Day {
    bars: Vec<Bar>,
    /// GPUs taken from running jobs by preemption.
    reclaimed: u32,
    /// Hours M1 and M2 waited before their first start.
    waits: [u32; 2],
    /// The hour the last job ended.
    last_end: u32,
    /// (hour, victim, preemptor).
    preemptions: Vec<(u32, usize, usize)>,
}

fn in_use(state: &[Run; 6], gone: &[bool; 6]) -> [u32; 2] {
    let mut u = [0, 0];
    for (k, job) in JOBS.iter().enumerate() {
        if state[k] == Run::Running && !gone[k] {
            u[job.cq] += job.gpus;
        }
    }
    u
}

/// The day under the given limits (mobility lends, vision borrows), the
/// `reclaimWithinCohort` policy and whether mobility's priority is higher.
#[allow(clippy::too_many_lines)]
fn day(lend: Option<u32>, borrow: Option<u32>, policy: usize, higher: bool) -> Day {
    let lends = [lend, None];
    let borrows = [None, borrow];
    let prio = [i32::from(higher), 0];
    let none = [false; 6];
    let mut state = [Run::Future; 6];
    let mut start = [0_u32; 6];
    let mut first: [Option<u32>; 6] = [None; 6];
    let mut bars = Vec::new();
    let mut reclaimed = 0;
    let mut preemptions = Vec::new();
    for t in 0..=HORIZON {
        for (k, job) in JOBS.iter().enumerate() {
            if state[k] == Run::Running && start[k] + job.hours == t {
                state[k] = Run::Done;
                bars.push(Bar {
                    job: k,
                    from: start[k],
                    to: t,
                    cut: false,
                });
            }
        }
        for (k, job) in JOBS.iter().enumerate() {
            if state[k] == Run::Future && job.arrive == t {
                state[k] = Run::Pending;
            }
        }
        let mut aside = [false; 6];
        loop {
            let u = in_use(&state, &none);
            let mut heads: Vec<usize> = (0..2)
                .filter_map(|c| {
                    (0..6)
                        .filter(|&k| JOBS[k].cq == c && state[k] == Run::Pending && !aside[k])
                        .min_by_key(|&k| (JOBS[k].arrive, k))
                })
                .collect();
            if heads.is_empty() {
                break;
            }
            heads.sort_by_key(|&k| {
                let c = JOBS[k].cq;
                (
                    u[c] + JOBS[k].gpus > NOMINAL[c],
                    -prio[c],
                    JOBS[k].arrive,
                    k,
                )
            });
            let k = heads[0];
            let c = JOBS[k].cq;
            let g = JOBS[k].gpus;
            if g <= available(c, u, lends, borrows) {
                state[k] = Run::Running;
                start[k] = t;
                if first[k].is_none() {
                    first[k] = Some(t);
                }
                continue;
            }
            let o = 1 - c;
            let may = match policy {
                2 => true,
                1 => prio[o] < prio[c],
                _ => false,
            };
            if !may || u[c] + g > NOMINAL[c] || u[o] <= NOMINAL[o] {
                aside[k] = true;
                continue;
            }
            let mut victims: Vec<usize> = (0..6)
                .filter(|&v| JOBS[v].cq == o && state[v] == Run::Running)
                .collect();
            victims.sort_by_key(|&v| (std::cmp::Reverse(start[v]), v));
            let mut gone = [false; 6];
            let fits = |gone: &[bool; 6]| g <= available(c, in_use(&state, gone), lends, borrows);
            let mut targets = Vec::new();
            for &v in &victims {
                if in_use(&state, &gone)[o] <= NOMINAL[o] {
                    continue;
                }
                gone[v] = true;
                targets.push(v);
                if fits(&gone) {
                    break;
                }
            }
            if !fits(&gone) {
                aside[k] = true;
                continue;
            }
            let mut j = targets.len().saturating_sub(1);
            while j > 0 {
                j -= 1;
                let v = targets[j];
                gone[v] = false;
                if fits(&gone) {
                    targets.remove(j);
                } else {
                    gone[v] = true;
                }
            }
            for &v in &targets {
                bars.push(Bar {
                    job: v,
                    from: start[v],
                    to: t,
                    cut: true,
                });
                state[v] = Run::Pending;
                reclaimed += JOBS[v].gpus;
                preemptions.push((t, v, k));
            }
            state[k] = Run::Running;
            start[k] = t;
            if first[k].is_none() {
                first[k] = Some(t);
            }
        }
    }
    for (k, job) in JOBS.iter().enumerate() {
        if state[k] == Run::Running {
            bars.push(Bar {
                job: k,
                from: start[k],
                to: start[k] + job.hours,
                cut: false,
            });
        }
    }
    let wait = |k: usize| first[k].map_or(HORIZON, |s| s - JOBS[k].arrive);
    Day {
        last_end: bars.iter().map(|b| b.to).max().unwrap_or(0),
        bars,
        reclaimed,
        waits: [wait(4), wait(5)],
        preemptions,
    }
}

pub struct Borrow {
    lend: u32,
    borrow: u32,
    policy: usize,
    higher: bool,
    day: Day,
}

/// The limit a slider stop sets: none at [`UNSET`].
fn limit(at: u32) -> Option<u32> {
    (at < UNSET).then_some(at)
}

fn limit_text(at: u32) -> String {
    limit(at).map_or_else(|| "not set".to_owned(), |l| format!("{l} GPUs"))
}

impl Borrow {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self::with(UNSET, UNSET, 0, false)
    }

    fn with(lend: u32, borrow: u32, policy: usize, higher: bool) -> Self {
        Self {
            lend,
            borrow,
            policy,
            higher,
            day: day(limit(lend), limit(borrow), policy, higher),
        }
    }

    fn mwait(&self) -> u32 {
        self.day.waits[0] + self.day.waits[1]
    }

    fn summary(&self) -> String {
        format!(
            "Mobility's jobs waited {} h in all; reclaim took {} GPUs from vision; the last job ended at hour {}.",
            self.mwait(),
            self.day.reclaimed,
            self.day.last_end
        )
    }
}

impl Figure for Borrow {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let x0 = 34.0;
        let hw = 18.0;
        let mut svg = Svg::new();
        svg.text(
            (4.0, 12.0),
            "lf-tiny",
            &format!(
                "mobility lendingLimit: {} · vision borrowingLimit: {}",
                limit_text(self.lend),
                limit_text(self.borrow)
            ),
        );
        svg.text(
            (4.0, 25.0),
            "lf-tiny",
            &format!(
                "reclaimWithinCohort: {} · mobility's priority: {}",
                POLICIES[self.policy],
                if self.higher {
                    "higher"
                } else {
                    "same as vision's"
                }
            ),
        );
        for h in (0..=AXIS_HOURS).step_by(2) {
            let x = x0 + hw * f64::from(h);
            svg.line((x, 34.0), (x, 186.0), "lf-rule");
            svg.text((x, 198.0), "lf-mid lf-tiny lf-muted", &h.to_string());
        }
        for (k, job) in JOBS.iter().enumerate() {
            let y = 38.0 + 24.0 * k as f64;
            svg.text(
                (4.0, y + 13.0),
                "lf-tiny lf-bold",
                &format!("{} {}", job.name, job.gpus),
            );
            let mut runs: Vec<&Bar> = self.day.bars.iter().filter(|b| b.job == k).collect();
            runs.sort_by_key(|b| b.from);
            let mut cursor = job.arrive;
            for b in runs {
                if b.from > cursor {
                    svg.line(
                        (x0 + hw * f64::from(cursor), y + 9.0),
                        (x0 + hw * f64::from(b.from), y + 9.0),
                        "lf-bad-line lf-dash",
                    );
                }
                let class = if b.cut {
                    "lf-fill-bad"
                } else if job.cq == 0 {
                    "lf-c1"
                } else {
                    "lf-c2"
                };
                let w = hw * f64::from(b.to - b.from);
                let x = x0 + hw * f64::from(b.from);
                svg.rect((x, y, w.max(2.0), 18.0), 2.0, class);
                let word = if b.cut {
                    "cut".to_owned()
                } else {
                    job.gpus.to_string()
                };
                svg.text((x + w / 2.0, y + 13.0), "lf-mid lf-tiny", &word);
                cursor = b.to;
            }
            svg.circle((x0 + hw * f64::from(job.arrive), y + 9.0), 2.5, "lf-dot");
        }
        svg.text(
            (4.0, 216.0),
            "lf-tiny lf-muted",
            "hours · dot: arrives · dashed: waits · red: run cut by preemption",
        );
        for (k, line) in wrap(&self.summary(), 66).iter().take(2).enumerate() {
            svg.text((4.0, 236.0 + 14.0 * k as f64), "lf-small lf-bold", line);
        }
        let cuts: Vec<String> = self
            .day
            .preemptions
            .iter()
            .map(|&(t, v, k)| format!("hour {t}: {} preempts {}", JOBS[k].name, JOBS[v].name))
            .collect();
        let said = if cuts.is_empty() {
            "No preemption.".to_owned()
        } else {
            cuts.join("; ")
        };
        for (k, line) in wrap(&said, 66).iter().take(2).enumerate() {
            svg.text((4.0, 268.0 + 14.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "lend",
                "lendingLimit of mobility",
                (0.0, f64::from(UNSET), 1.0),
                f64::from(self.lend),
                limit_text(self.lend),
            ),
            slider(
                "borrow",
                "borrowingLimit of vision",
                (0.0, f64::from(UNSET), 1.0),
                f64::from(self.borrow),
                limit_text(self.borrow),
            ),
            pick("policy", "reclaimWithinCohort", &POLICIES, self.policy),
            toggle(
                "higher",
                "Mobility's jobs have the higher priority",
                self.higher,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let (mut lend, mut borrow, mut policy, mut higher) =
            (self.lend, self.borrow, self.policy, self.higher);
        if let Some(v) = action.set("lend") {
            lend = stop(v, 0, UNSET);
        }
        if let Some(v) = action.set("borrow") {
            borrow = stop(v, 0, UNSET);
        }
        if let Some(i) = action.picked("policy") {
            policy = i.min(POLICIES.len() - 1);
        }
        if action.pressed() == Some("higher") {
            higher = !higher;
        }
        *self = Self::with(lend, borrow, policy, higher);
    }

    fn readout(&self) -> String {
        format!(
            "With mobility's lendingLimit {}, vision's borrowingLimit {} and reclaimWithinCohort {}: {}",
            limit_text(self.lend),
            limit_text(self.borrow),
            POLICIES[self.policy],
            self.summary()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "mwait" => is(want, self.mwait()),
            "policy" => want.parse::<usize>().is_ok_and(|w| w == self.policy),
            "reclaimed" => is(want, self.day.reclaimed),
            _ => false,
        })
    }
}

// A gang against quota, topology and Volcano.

const NODE_FREE: [u32; 3] = [4, 3, 1];
const NODE_GPUS: u32 = 4;
const JOB_GPUS: u32 = 8;
const SIZES: [u32; 4] = [1, 2, 4, 8];
const SIZE_NAMES: [&str; 4] = ["1 GPU", "2 GPUs", "4 GPUs", "8 GPUs"];
const GATES: [&str; 3] = ["Kueue, quota only", "Kueue with TAS", "Volcano gang"];

pub struct Fit {
    gate: usize,
    size: usize,
    ready: bool,
}

impl Fit {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            gate: 0,
            size: 0,
            ready: false,
        }
    }

    fn per_pod(&self) -> u32 {
        SIZES[self.size]
    }

    fn pods(&self) -> u32 {
        JOB_GPUS / self.per_pod()
    }

    /// Pods on each node, placed on the first node with room.
    fn placement(&self) -> [u32; 3] {
        let mut left = self.pods();
        let mut out = [0; 3];
        for (n, &free) in NODE_FREE.iter().enumerate() {
            let k = (free / self.per_pod()).min(left);
            out[n] = k;
            left -= k;
        }
        out
    }

    fn whole(&self) -> bool {
        self.placement().iter().sum::<u32>() == self.pods()
    }

    /// Pods bound to nodes.
    fn placed(&self) -> [u32; 3] {
        if self.whole() || self.gate == 0 {
            self.placement()
        } else {
            [0; 3]
        }
    }

    fn bound(&self) -> u32 {
        self.placed().iter().sum()
    }

    /// GPUs held by pods of a job that cannot train.
    fn idle(&self) -> u32 {
        if self.whole() {
            0
        } else {
            self.bound() * self.per_pod()
        }
    }

    fn quota_held(&self) -> u32 {
        match self.gate {
            0 => JOB_GPUS,
            1 if self.whole() => JOB_GPUS,
            _ => 0,
        }
    }

    fn state_line(&self) -> String {
        match (self.gate, self.whole()) {
            (2, true) => "PodGroup Running: the statement committed all pods.".to_owned(),
            (2, false) => "PodGroup Inqueue: each session's statement is discarded.".to_owned(),
            (1, false) => "Workload waits: TAS finds no placement, no quota reserved.".to_owned(),
            _ => format!(
                "Workload admitted: {} GPUs of quota reserved.",
                self.quota_held()
            ),
        }
    }

    fn story(&self) -> String {
        let pods = self.pods();
        if self.whole() {
            return format!(
                "All {} fit on the nodes, so every gate lets the job run whole.",
                counted(pods as usize, "pod", "pods")
            );
        }
        match self.gate {
            0 => {
                let held = self.idle();
                let base = format!(
                    "{} of {pods} pods bound, the rest Pending: {held} GPUs held by a job that cannot train.",
                    self.bound()
                );
                if self.ready {
                    format!(
                        "{base} At waitForPodsReady's timeout Kueue evicts and requeues it, and the next admission holds them again."
                    )
                } else {
                    format!("{base} Nothing releases them until a node frees room.")
                }
            }
            1 => "Kueue counted each node's free GPUs first: no placement for every pod, so no admission. The GPUs stay free for others.".to_owned(),
            _ => "The allocate action places tasks in a statement and finds too few: it discards it. No pod binds and the GPUs stay free.".to_owned(),
        }
    }
}

impl Figure for Fit {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (4.0, 12.0),
            "lf-small lf-bold",
            &format!(
                "{}: 8 GPUs as {} of {}",
                GATES[self.gate],
                counted(self.pods() as usize, "pod", "pods"),
                SIZE_NAMES[self.size]
            ),
        );
        let placed = self.placed();
        let trains = self.whole();
        for (n, &free) in NODE_FREE.iter().enumerate() {
            let x = 4.0 + 132.0 * n as f64;
            svg.rect((x, 22.0, 124.0, 128.0), 4.0, "lf-box");
            svg.text(
                (x + 62.0, 38.0),
                "lf-mid lf-small lf-bold",
                &format!("gpu-{} ({free} free)", n + 1),
            );
            let ours = placed[n] * self.per_pod();
            for g in 0..NODE_GPUS {
                let y = 46.0 + 24.0 * f64::from(g);
                let (class, word) = if g < ours {
                    if trains {
                        ("lf-fill-good", "trains")
                    } else {
                        ("lf-fill-warn", "held, idle")
                    }
                } else if g < free {
                    ("lf-box", "free")
                } else {
                    ("lf-c1", "sweep trial")
                };
                svg.rect((x + 8.0, y, 108.0, 20.0), 3.0, class);
                svg.text((x + 62.0, y + 14.0), "lf-mid lf-tiny", word);
            }
        }
        svg.text((4.0, 168.0), "lf-small", &self.state_line());
        svg.text(
            (4.0, 184.0),
            "lf-small",
            &format!(
                "Pods bound: {} of {}; GPUs held idle: {}.",
                self.bound(),
                self.pods(),
                self.idle()
            ),
        );
        for (k, line) in wrap(&self.story(), 64).iter().take(4).enumerate() {
            svg.text((4.0, 206.0 + 14.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("gate", "Who decides", &GATES, self.gate),
            pick("size", "Each pod asks for", &SIZE_NAMES, self.size),
            toggle("ready", "Kueue's waitForPodsReady", self.ready),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("gate") {
            self.gate = i.min(GATES.len() - 1);
        }
        if let Some(i) = action.picked("size") {
            self.size = i.min(SIZES.len() - 1);
        }
        if action.pressed() == Some("ready") {
            self.ready = !self.ready;
        }
    }

    fn readout(&self) -> String {
        format!(
            "{}, pods of {}: {} of {} bound, {} GPUs held idle, and the job {}.",
            GATES[self.gate],
            SIZE_NAMES[self.size],
            self.bound(),
            self.pods(),
            self.idle(),
            if self.whole() {
                "trains"
            } else {
                "does not train"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "size" => is(want, self.per_pod()),
            "idle" => is(want, self.idle()),
            "trains" => flag(want, self.whole()),
            _ => false,
        })
    }
}

// Volcano's dominant-resource order.

/// CPUs and GPUs of the pool.
const POOL: [u32; 2] = [96, 8];
/// Dominant shares are kept as whole numbers over this: CPUs × 8 and GPUs
/// × 96, so that equal shares compare equal.
const SHARE_SCALE: u32 = 96 * 8;

#[derive(Clone, Copy, Debug)]
struct Team {
    name: &'static str,
    task: [u32; 2],
    tasks: u32,
}

const TEAMS: [Team; 3] = [
    Team {
        name: "sweep",
        task: [4, 1],
        tasks: 8,
    },
    Team {
        name: "prep",
        task: [8, 0],
        tasks: 12,
    },
    Team {
        name: "tune",
        task: [8, 2],
        tasks: 3,
    },
];
const TEAM_NAMES: [&str; 3] = ["sweep", "prep", "tune"];

pub struct Drf {
    held: [u32; 3],
    out: [bool; 3],
    guess: usize,
    streak: u32,
    best: u32,
    log: Vec<String>,
}

fn share_text(share: u32) -> String {
    format!("{:.3}", f64::from(share) / f64::from(SHARE_SCALE))
}

impl Drf {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            held: [0; 3],
            out: [false; 3],
            guess: 0,
            streak: 0,
            best: 0,
            log: Vec::new(),
        }
    }

    fn used(&self) -> [u32; 2] {
        let mut u = [0, 0];
        for (i, team) in TEAMS.iter().enumerate() {
            u[0] += self.held[i] * team.task[0];
            u[1] += self.held[i] * team.task[1];
        }
        u
    }

    /// Team `i`'s dominant share, times [`SHARE_SCALE`].
    fn share(&self, i: usize) -> u32 {
        let t = TEAMS[i];
        (self.held[i] * t.task[0] * (SHARE_SCALE / POOL[0]))
            .max(self.held[i] * t.task[1] * (SHARE_SCALE / POOL[1]))
    }

    /// The job the order takes next: not ready first, then the lower
    /// share, then the earlier creation.
    fn next(&self) -> Option<usize> {
        (0..3)
            .filter(|&i| !self.out[i] && self.held[i] < TEAMS[i].tasks)
            .min_by_key(|&i| (self.held[i] >= 1, self.share(i), i))
    }

    fn step(&mut self) {
        let Some(i) = self.next() else {
            return;
        };
        if self.guess == i {
            self.streak += 1;
            self.best = self.best.max(self.streak);
        } else {
            self.streak = 0;
        }
        let used = self.used();
        let task = TEAMS[i].task;
        if used[0] + task[0] <= POOL[0] && used[1] + task[1] <= POOL[1] {
            self.held[i] += 1;
            self.log.push(format!(
                "{} gets task {}: share {}",
                TEAMS[i].name,
                self.held[i],
                share_text(self.share(i))
            ));
        } else {
            self.out[i] = true;
            self.log.push(format!(
                "{}'s next task does not fit: out for this session",
                TEAMS[i].name
            ));
        }
    }
}

/// The session played to its end.
fn final_session() -> Drf {
    let mut d = Drf::new(&fig("kq-drf"));
    while d.next().is_some() {
        d.step();
    }
    d
}

impl Figure for Drf {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let used = self.used();
        svg.text(
            (4.0, 12.0),
            "lf-small lf-bold",
            &format!(
                "Free: {} of 96 CPUs, {} of 8 GPUs",
                POOL[0] - used[0],
                POOL[1] - used[1]
            ),
        );
        svg.text((150.0, 30.0), "lf-mid lf-tiny lf-muted", "CPUs");
        svg.text((282.0, 30.0), "lf-mid lf-tiny lf-muted", "GPUs");
        svg.text((396.0, 30.0), "lf-end lf-tiny lf-muted", "share");
        for (i, team) in TEAMS.iter().enumerate() {
            let y = 38.0 + 34.0 * i as f64;
            svg.text((4.0, y + 12.0), "lf-small lf-bold", team.name);
            svg.text(
                (4.0, y + 25.0),
                "lf-tiny lf-muted",
                &format!(
                    "{} of {} tasks{}",
                    self.held[i],
                    team.tasks,
                    if self.out[i] { ", out" } else { "" }
                ),
            );
            for (r, x) in [(0_usize, 90.0), (1, 222.0)] {
                svg.rect((x, y + 4.0, 120.0, 16.0), 2.0, "lf-box");
                let part = f64::from(self.held[i] * team.task[r]) / f64::from(POOL[r]);
                if part > 0.0 {
                    svg.rect(
                        (x, y + 4.0, 120.0 * part, 16.0),
                        2.0,
                        if i == 0 {
                            "lf-c1"
                        } else if i == 1 {
                            "lf-c2"
                        } else {
                            "lf-c3"
                        },
                    );
                }
                svg.text(
                    (x + 60.0, y + 16.0),
                    "lf-mid lf-tiny",
                    &(self.held[i] * team.task[r]).to_string(),
                );
            }
            svg.text(
                (396.0, y + 16.0),
                "lf-end lf-small lf-mono",
                &share_text(self.share(i)),
            );
        }
        svg.text(
            (4.0, 156.0),
            "lf-small",
            &format!(
                "Your guess: {}. Right in a row: {} (best {}).",
                TEAM_NAMES[self.guess], self.streak, self.best
            ),
        );
        if self.next().is_none() {
            svg.text((4.0, 172.0), "lf-small lf-bold", "The session is over.");
        }
        for (k, line) in self.log.iter().rev().take(5).enumerate() {
            svg.text(
                (4.0, 192.0 + 16.0 * k as f64),
                if k == 0 {
                    "lf-small lf-bold"
                } else {
                    "lf-small lf-muted"
                },
                line,
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("guess", "Next to be taken", &TEAM_NAMES, self.guess),
            button("next", "Allocate next", self.next().is_some()),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("guess") {
            self.guess = i.min(TEAM_NAMES.len() - 1);
        }
        match action.pressed() {
            Some("next") => self.step(),
            Some("reset") => {
                let guess = self.guess;
                *self = Self::new(&fig("kq-drf"));
                self.guess = guess;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        format!(
            "Dominant shares: sweep {}, prep {}, tune {}; your guess is {}, {} right in a row, best {}.",
            share_text(self.share(0)),
            share_text(self.share(1)),
            share_text(self.share(2)),
            TEAM_NAMES[self.guess],
            self.streak,
            self.best
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "run" => want.parse::<u32>().is_ok_and(|w| self.best >= w),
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

    #[test]
    fn the_numbers_of_the_text() {
        // The quota question, and its two slips.
        assert_eq!(available(1, [1, 8], [Some(6), None], [None, Some(4)]), 4);
        assert_eq!(available(1, [1, 8], [Some(6), None], [None, None]), 6);
        assert_eq!(available(1, [1, 8], [None, None], [None, None]), 7);
        // A ClusterQueue below its kept quota uses it first.
        assert_eq!(available(0, [1, 8], [Some(6), None], [None, None]), 1 + 6);
        // The day with no limits and no reclaim: mobility waits 2 h a job.
        let plain = day(None, None, 0, false);
        assert_eq!(plain.waits, [2, 2]);
        assert_eq!(plain.reclaimed, 0);
        assert_eq!(plain.last_end, 10);
        // Reclaim with Any: V4 at hour 3, V3 at hour 4.
        let any = day(None, None, 2, false);
        assert_eq!(any.reclaimed, 6);
        assert_eq!(any.preemptions, vec![(3, 3, 4), (4, 2, 5)]);
        assert_eq!(any.waits, [0, 0]);
        assert_eq!(any.last_end, 15);
        let restarts: Vec<(usize, u32)> = any
            .bars
            .iter()
            .filter(|b| !b.cut && (b.job == 2 || b.job == 3))
            .map(|b| (b.job, b.from))
            .collect();
        assert!(restarts.contains(&(2, 5)) && restarts.contains(&(3, 7)));
        // The slips: LowerPriority with equal priority takes nothing; with
        // mobility higher it takes the same 6.
        assert_eq!(day(None, None, 1, false).reclaimed, 0);
        assert_eq!(day(None, None, 1, true).reclaimed, 6);
        // A lending limit of 4: M1 at once, M2 an hour late.
        assert_eq!(day(Some(4), None, 0, false).waits, [0, 1]);
        // Nothing lent: the day ends at 18.
        assert_eq!(day(Some(0), None, 0, false).last_end, 18);
        // The dominant shares.
        let end = final_session();
        assert_eq!(end.held, [4, 8, 2]);
        assert_eq!(end.used(), [96, 8]);
        assert_eq!(share_text(end.share(1)), "0.667");
        assert_eq!(share_text(end.share(0)), "0.500");
        assert_eq!(share_text(end.share(2)), "0.500");
        assert_eq!(wrap("a bb ccc dd", 6), vec!["a bb", "ccc dd"]);
    }

    #[test]
    fn the_lesson_holds_its_shape() {
        let lesson = batch();
        let n = lesson.steps.len();
        assert!((22..=25).contains(&n), "{n} steps");
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, learn_types::Answer::Goal { .. }))
            .count();
        assert!(goals >= 2);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, learn_types::Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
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
                assert!(body.ends_with("Next: the software a job runs."));
            }
            _ => panic!("the lesson must end with text"),
        }
    }

    #[test]
    fn only_a_pending_check_holds_quota_unadmitted() {
        let mut found = Vec::new();
        for free in 0..=8 {
            for check in [false, true] {
                for state in 0..4 {
                    let a = Admit { free, check, state };
                    if a.reached("reserved=1&admitted=0") {
                        found.push((free, check, state));
                    }
                    // A Job is unsuspended exactly when admitted.
                    assert_eq!(a.admitted(), a.steps()[6].1 == Some(true));
                }
            }
        }
        assert!(!found.is_empty());
        assert!(found.iter().all(|&(f, c, s)| f >= ASK && c && s == 0));
        assert_eq!(found.len(), 5);
        let mut a = Admit::new(&fig("kq-admit"));
        assert!(a.admitted());
        a.act(&press("check"));
        assert!(a.reached("reserved=1&admitted=0"));
        a.act(&choose("state", 2));
        assert!(!a.reserved());
        a.act(&choose("state", 3));
        assert_eq!(a.stage(), Stage::Deactivated);
        a.act(&set("free", 3.0));
        assert_eq!(a.stage(), Stage::NoQuota);
    }

    fn settings() -> Vec<(u32, u32, usize, bool)> {
        let mut all = Vec::new();
        for lend in 0..=UNSET {
            for borrow in 0..=UNSET {
                for policy in 0..3 {
                    for higher in [false, true] {
                        all.push((lend, borrow, policy, higher));
                    }
                }
            }
        }
        all
    }

    #[test]
    fn without_reclaim_only_lending_nothing_starts_mobility_at_once() {
        for (lend, borrow, policy, higher) in settings() {
            let b = Borrow::with(lend, borrow, policy, higher);
            // Every job ends within the day, and no ClusterQueue ever runs
            // more than the cohort has.
            assert!(b.day.last_end <= HORIZON);
            assert_eq!(b.day.bars.iter().filter(|x| !x.cut).count(), 6);
            for h in 0..HORIZON {
                let on: u32 = b
                    .day
                    .bars
                    .iter()
                    .filter(|x| x.from <= h && h < x.to)
                    .map(|x| JOBS[x.job].gpus)
                    .sum();
                assert!(on <= 16);
            }
            let tight = limit(lend)
                .unwrap_or(UNSET)
                .min(limit(borrow).unwrap_or(UNSET))
                <= 1;
            if policy == 0 {
                assert_eq!(b.reached("mwait=0&policy=0"), tight, "{lend} {borrow}");
                if tight {
                    assert_eq!(b.day.last_end, 18);
                }
                assert_eq!(b.day.reclaimed, 0);
            }
            if policy == 1 && !higher {
                assert_eq!(b.day.reclaimed, 0);
            }
        }
        assert!(!Borrow::new(&fig("kq-borrow")).reached("mwait=0&policy=0"));
        let mut b = Borrow::new(&fig("kq-borrow"));
        b.act(&set("lend", 1.0));
        assert!(b.reached("mwait=0&policy=0"));
        let mut b = Borrow::new(&fig("kq-borrow"));
        b.act(&choose("policy", 2));
        assert!(b.reached("reclaimed=6") && b.reached("mwait=0"));
        assert_eq!(b.controls().len(), 4);
    }

    #[test]
    fn reclaim_takes_the_newest_and_only_what_it_needs() {
        let any = day(None, None, 2, false);
        // V4 alone was enough for M1: V3, admitted earlier, stayed.
        assert_eq!(any.preemptions[0].1, 3);
        // Each victim's run is drawn cut at the hour of its preemption.
        for &(t, v, _) in &any.preemptions {
            assert!(any.bars.iter().any(|b| b.job == v && b.cut && b.to == t));
        }
        // A kept quota of 4 lets M1 in without preemption even under Any;
        // M2 still takes V3.
        let four = day(Some(4), None, 2, false);
        assert_eq!(four.preemptions, vec![(4, 2, 5)]);
        assert_eq!(four.reclaimed, 4);
    }

    #[test]
    fn only_a_whole_gang_check_spares_the_gpus() {
        let mut found = Vec::new();
        for gate in 0..3 {
            for size in 0..4 {
                for ready in [false, true] {
                    let f = Fit { gate, size, ready };
                    if f.reached("size=2&idle=0") {
                        found.push(gate);
                    }
                    // With pods of one size, first fit reaches the most.
                    let most: u32 = NODE_FREE.iter().map(|n| n / f.per_pod()).sum();
                    assert_eq!(f.placement().iter().sum::<u32>(), most.min(f.pods()));
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        assert_eq!(found, vec![1, 2]);
        // gpu-1 is all free already; one more free GPU on gpu-2 or gpu-3
        // gives a fourth pod of 2.
        let fits_with = |free: [u32; 3]| free.iter().map(|n| n / 2).sum::<u32>() >= 4;
        assert_eq!(NODE_FREE[0], NODE_GPUS);
        assert!(!fits_with(NODE_FREE));
        assert!(fits_with([4, 4, 1]) && fits_with([4, 3, 2]));
        let two = Fit {
            gate: 0,
            size: 1,
            ready: false,
        };
        assert_eq!((two.bound(), two.idle()), (3, 6));
        let eight = Fit {
            gate: 0,
            size: 3,
            ready: false,
        };
        assert_eq!((eight.bound(), eight.idle(), eight.quota_held()), (0, 0, 8));
        for gate in 0..3 {
            let one = Fit {
                gate,
                size: 0,
                ready: false,
            };
            assert!(one.whole());
        }
        assert!(!Fit::new(&fig("kq-fit")).reached("size=2&idle=0"));
    }

    #[test]
    fn the_drf_order_is_the_one_explained() {
        let mut d = Drf::new(&fig("kq-drf"));
        let mut order = Vec::new();
        while let Some(i) = d.next() {
            order.push(TEAM_NAMES[i]);
            d.step();
        }
        assert_eq!(
            order,
            vec![
                "sweep", "prep", "tune", "prep", "sweep", "prep", "sweep", "prep", "tune", "prep",
                "sweep", "prep", "sweep", "prep", "tune", "prep", "prep"
            ]
        );
        assert_eq!(d.out, [true, true, true]);
        // Following the rule reaches the goal; a wrong guess breaks a run.
        let mut f = Drf::new(&fig("kq-drf"));
        assert!(!f.reached("run=3"));
        f.act(&choose("guess", 1));
        f.act(&press("next"));
        assert_eq!(f.streak, 0);
        for _ in 0..3 {
            let n = f.next().unwrap_or(0);
            f.act(&choose("guess", n));
            f.act(&press("next"));
        }
        assert!(f.reached("run=3"));
        f.act(&press("reset"));
        assert!(!f.reached("run=3"));
    }

    #[test]
    fn every_figure_draws_with_its_labels() {
        let a = Admit::new(&fig("kq-admit")).draw();
        assert!(a.contains("Quota reserved") && a.contains("suspend: false"));
        let b = Borrow::new(&fig("kq-borrow")).draw();
        assert!(b.contains("V4 2") && b.contains("No preemption."));
        let mut bb = Borrow::new(&fig("kq-borrow"));
        bb.act(&choose("policy", 2));
        assert!(bb.draw().contains("hour 3: M1 preempts V4"));
        let f = Fit::new(&fig("kq-fit")).draw();
        assert!(f.contains("gpu-3 (1 free)") && f.contains("trains"));
        let d = Drf::new(&fig("kq-drf")).draw();
        assert!(d.contains("Free: 96 of 96 CPUs, 8 of 8 GPUs"));
    }
}
