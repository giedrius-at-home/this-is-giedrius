//! Lesson 6: GPUs in Kubernetes.
//!
//! Its figures: one A100 40 GB offered to five pods whole, time-sliced,
//! through MPS or split by MIG, with a pod that leaks memory or faults;
//! the A100 40 GB's MIG placements as a grid to partition; three nodes'
//! ResourceSlices and a ResourceClaim whose selectors you write; and four
//! GPU nodes on which the sweep's trials and the fine-tune are scored and
//! placed with and without a rule that packs GPUs.
//!
//! Kubernetes is pinned at 1.37 (1.37.4). Read on 9 and 10 December 2026:
//! the 1.37 documentation pages Device Plugins, Schedule GPUs, Dynamic
//! Resource Allocation (with DRA API, How DRA works and DRA features),
//! Resource Bin Packing and Topology Manager; the DRA post of 3 September
//! 2026; the source at tag `v1.37.4`: `pkg/features/kube_features.go`,
//! `staging/src/k8s.io/api/resource/v1/types.go`,
//! `staging/src/k8s.io/dynamic-resource-allocation/deviceattribute/attribute.go`,
//! `pkg/scheduler/apis/config/v1/defaults.go`,
//! `pkg/scheduler/framework/plugins/noderesources/fit.go`,
//! `resource_allocation.go`, `least_allocated.go`, `most_allocated.go`,
//! `balanced_allocation.go` and `pkg/scheduler/framework/plugins/helper/spread.go`.
//! NVIDIA: the device plugin's README at tag `v0.20.2`; GPU Operator v26.7.3's
//! Overview, Getting Started and MIG pages; the DRA driver for GPUs at tag
//! `v0.5.1` (README, release notes, `cmd/gpu-kubelet-plugin/deviceinfo.go`,
//! `partitions.go`, the Helm chart's `deviceclass-gpu.yaml` and
//! `values.yaml`, `demo/specs/quickstart/v1/gpu-test1.yaml`); the MIG user
//! guide (last updated 4 November 2026) and the MPS documentation (last
//! updated 11 November 2026). Slurm: `gres.html` of 26.11. The Slurm runs
//! in the text ran on the learner's laptops (Slurm 25.11.2); no Kubernetes
//! runs anywhere, and the figures run the rules above as models.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![gpus()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "kgpu-share" => Box::new(Share::new(spec)),
        "kgpu-mig" => Box::new(Mig::new(spec)),
        "kgpu-dra" => Box::new(Dra::new(spec)),
        "kgpu-pack" => Box::new(Pack::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn gpus() -> Lesson {
    let shared = 8 * 4;
    let mps_limit = GPU_GIB / 5.0;
    let five_use = PODS.iter().map(|p| p.uses).sum::<f64>();
    let best = best_fits();
    let need = 24_usize.div_ceil(best);
    let sliced = sweep_gpu_hours(4, 1.0 / 4.0);
    let whole = sweep_gpu_hours(1, 1.0);
    let mig = sweep_gpu_hours(4, 1.0 / 7.0);
    let sliced_hours = trial_hours(1.0 / 4.0);
    let mig_hours = trial_hours(1.0 / 7.0);
    let spread = trials_until_blocked(Strategy::Least);
    let packed = trials_until_blocked(Strategy::MostGpu) - 1;
    let first = node_score(Strategy::MostGpu, [0, 0, 0], TRIAL);
    let second = node_score(Strategy::MostGpu, TRIAL, TRIAL);
    let least_first = node_score(Strategy::Least, [0, 0, 0], TRIAL);
    let least_second = node_score(Strategy::Least, TRIAL, TRIAL);
    Lesson::new("schedulers", "gpus", "GPUs in Kubernetes", 35)
        .summary("Give pods GPUs the two ways Kubernetes 1.37 knows: through a device plugin that counts whole GPUs, shared by time-slicing, MPS or MIG with what each isolates, and through Dynamic Resource Allocation with claims that select devices by their attributes; then keep a node's GPUs together for the job that needs them, and set it all beside Slurm's GRES run on your own laptops.")
        .text(
            r##"
*Kubernetes: pods, the scheduler, the control loop* ended on a gap: kube-scheduler adds up CPU and memory, and nothing else it was born knowing. A GPU is not one of Kubernetes' own resources. It comes in from outside, in one of two ways, which this lesson takes in turn: a **device plugin**, which turns a node's GPUs into a number, and **Dynamic Resource Allocation** (DRA), which describes each device so that a pod can ask for the one it wants.

The pins: Kubernetes 1.37 (1.37.4), its documentation and its source at tag `v1.37.4`; NVIDIA's device plugin v0.20.2, GPU Operator v26.7.3 and DRA driver for GPUs v0.5.1, the newest release of each on 9 December 2026; NVIDIA's MIG user guide and MPS documentation as published then. No cluster runs here: every `kubectl`, `helm` and YAML is **not run**, and the figures run the documented rules as models. The Slurm part at the end did run, on your laptops.

**The device plugin API** (the *Device Plugins* page; stable since 1.26). A plugin is a program on each GPU node, usually a DaemonSet's pod. It serves gRPC on a Unix socket under `/var/lib/kubelet/device-plugins/` and registers with the kubelet through `kubelet.sock` there, sending its socket's name, its API version, and a resource name of the form `vendor-domain/resourcetype`: "an NVIDIA GPU is advertised as `nvidia.com/gpu`". Then:

1. **ListAndWatch** streams the plugin's devices, each an ID and a health: "Whenever a Device state change or a Device disappears, ListAndWatch returns the new list". The kubelet puts the count into the node's status, for example `nvidia.com/gpu: 4`.
2. The scheduler treats that number like any other request: NodeResourcesFit subtracts what pods bound to the node have asked for, and a node that is short fails with `Insufficient nvidia.com/gpu`.
3. **Allocate** "is called during container creation": the kubelet has chosen free device IDs and asks the plugin how to give them to the container. The answer can carry environment variables, device nodes, mounts and CDI device names, which the kubelet hands to the container runtime.

When a device turns unhealthy, "the kubelet will decrease the allocatable count for this resource on the Node", capacity unchanged, and "Pods that were assigned to the failed devices will continue be assigned to this device."
"##,
        )
        .text(
            r##"
**Asking for one.** A sweep trial as a pod (a sketch; the image is the course's example registry):

```yaml
apiVersion: v1
kind: Pod
metadata:
  name: sweep-trial-7
spec:
  restartPolicy: Never
  containers:
  - name: trial
    image: registry.example.eu/sweep:2.1
    resources:
      limits:
        nvidia.com/gpu: 1
```

The rules, from the *Device Plugins* page: "Extended resources are only supported as integer resources and cannot be overcommitted", and "Devices cannot be shared between containers". From *Schedule GPUs*: GPUs "are only supposed to be specified in the `limits` section": a limit alone makes the request equal to it, a request and a limit must be equal, and "You cannot specify GPU `requests` without specifying `limits`." In this model a GPU is a whole device or nothing.

**The NVIDIA stack on a node.** Before that pod can run, a node needs: the **driver** (kernel modules and libraries such as `libcuda.so`); the **NVIDIA Container Toolkit**, which has the container runtime put the device nodes and the driver's libraries into a container; the **device plugin**, which, run on its own, by default hands the toolkit the chosen GPUs in the environment variable `NVIDIA_VISIBLE_DEVICES` (`deviceListStrategy` `envvar`, by UUID), while GPU Operator v26.7.3 enables CDI by default (`cdi.enabled: true` in its `values.yaml`) and switches the plugin to CDI device names (`cdi-annotations,cdi-cri`, set in its `transformDevicePluginCtrForCDI`); **GPU Feature Discovery**, which labels the node, with `nvidia.com/gpu.product`, `nvidia.com/gpu.count`, `nvidia.com/mig.capable` and more, so that a `nodeSelector` can choose a kind of GPU; the **DCGM exporter** for monitoring; and on GPUs that have MIG, the **MIG manager**. GPU Operator v26.7.3 installs and manages them all, with a validator and Node Feature Discovery ("By default, NFD master and worker are automatically deployed by the Operator"), as one Helm release. From its *Getting Started* page (**not run**):

```
helm repo add nvidia https://helm.ngc.nvidia.com/nvidia \
    && helm repo update
helm install --wait --generate-name \
    -n gpu-operator --create-namespace \
    nvidia/gpu-operator \
    --version=v26.7.3
```
"##,
        )
        .multi(
            "gpurules",
            "A node has 2 free GPUs advertised by the device plugin. Which of these pods does Kubernetes 1.37 accept and run there? Tick all.",
            &[
                "One container with `limits: {nvidia.com/gpu: 1}` and no requests.",
                "One container with `requests: {nvidia.com/gpu: 1}` and no limits.",
                "One container with `limits: {nvidia.com/gpu: 0.5}`, to share a GPU with another pod.",
                "One container with a GPU request of 1 and a limit of 2, to burst when a second GPU is free.",
                "Two containers, each with `limits: {nvidia.com/gpu: 1}`.",
                "Two containers that each ask for 1 GPU, given the same GPU because they are in one pod.",
            ],
            &[0, 4],
            "The first and the fifth. A limit alone is the usual form: the request is set equal to it. Two containers with 1 each make a pod that asks for 2; the node has 2, so it fits, and each container gets its own device, because \"Devices cannot be shared between containers\".
\nThe rest break a rule. A request without a limit is not allowed; a request and a limit must be equal, since nothing can be overcommitted; and an extended resource is a whole number, so 0.5 is refused. The tempting one is the half GPU: sharing exists, but not by fractions in a pod's spec. It is set up on the node, by the plugin, as the next step shows.",
        )
        .hint("Three rules: integers only, requests equal to limits, no device shared between containers.")
        .text(
            r##"
**Sharing a GPU through the device plugin.** The plugin's configuration has a `sharing` section (README at `v0.20.2`) that makes it advertise each GPU more than once. Time-slicing:

```yaml
version: v1
sharing:
  timeSlicing:
    resources:
    - name: nvidia.com/gpu
      replicas: 10
```

"If this configuration were applied to a node with 8 GPUs on it, the plugin would now advertise 80 `nvidia.com/gpu` resources to Kubernetes instead of 8." With `renameByDefault: true` they are advertised as `nvidia.com/gpu.shared` instead. What a replica is, in the README's words: "the plugin simply creates 10 references to each GPU and indiscriminately hands them out to anyone that asks for them". The GPU then runs their processes in turn, and "nothing special is done to isolate workloads that are granted replicas from the same underlying GPU, and each workload has access to the GPU memory and runs in the same fault-domain as of all the others (meaning if one workload crashes, they all do)." Asking for 2 replicas "does not imply that you will get guaranteed access to a proportional amount of compute power"; `failRequestsGreaterThanOne: true` makes such a request fail, which the README recommends, though it is off by default.

**MPS** is the same with `sharing.mps` in place of `sharing.timeSlicing`, but with limits: "the amount of memory allowed per client (i.e. per partition) is managed by the MPS control daemon and limited to an equal fraction of the total device memory", and the daemon "also limits the amount of compute capacity that can be consumed by a client". What MPS does not fence, from NVIDIA's MPS documentation: "MPS client processes have fully isolated GPU address spaces", yet "A fatal GPU fault generated by a Volta MPS client process will be reported to all the clients running on the subset of GPUs in which the fatal fault is contained" (so on Volta and later; before Volta, "the MPS server shuts down after encountering a fatal fault"), and "it is the responsibility of the affected clients to exit". The README calls MPS sharing experimental (since v0.15.0) and "not supported on devices with MIG enabled"; time-slicing and MPS are mutually exclusive, and either applies to every GPU of the node.
"##,
        )
        .number(
            "shared",
            "A node has 8 A100 GPUs, and the plugin's configuration is time-slicing of `nvidia.com/gpu` with `renameByDefault: true` and `replicas: 4`. How many of the shared resource does the node advertise?",
            f64::from(shared),
            "",
            &format!(
                "{shared}, as `nvidia.com/gpu.shared: {shared}`: 8 GPUs × 4 replicas. Up to {shared} pods that each ask for `nvidia.com/gpu.shared: 1` can be bound there, four to a GPU, with nothing between them but the GPU's turn-taking.
\nThe name is the point of `renameByDefault`: a pod written for a whole GPU asks for `nvidia.com/gpu`, which this node no longer advertises, so it cannot land on a shared GPU by accident. If you answered 8, you counted GPUs, not replicas; if 4, the replicas of one GPU."
            ),
        )
        .hint("Each GPU is advertised once per replica.")
        .text(
            r##"
**MIG: partitions in hardware.** Multi-Instance GPU splits a GPU into "up to seven separate GPU Instances", in which "each instance's processors have separate and isolated paths through the entire memory system", to give "a defined quality of service (QoS) with fault isolation for different clients" (the MIG user guide). Only some GPUs from Ampere on have it: the guide's list holds the A100, A30, H100, H200, H20, the Blackwell data-centre GPUs and the RTX PRO Blackwell cards, among others. Your laptops' GPUs are consumer cards without MIG. Inside a Slurm step on laptopone, `nvidia-smi -q` says so (five of its lines as printed, the lines between them left out; Slurm 25.11.2, 10 December 2026):

```
    Product Name                                       : NVIDIA GeForce RTX 3050 Ti Laptop GPU
    Product Architecture                               : Ampere
    MIG Mode
        Current                                        : N/A
        Pending                                        : N/A
```

The profiles of the A100 40 GB (A100-SXM4-40GB), from the guide's table and its `nvidia-smi mig -lgip` example, with the memory in GiB as that output gives it:

- `1g.5gb`: 1/7 of the SMs, 1/8 of the memory, 4.75 GiB; up to 7 on a GPU.
- `1g.10gb`: 1/7 and 2/8, 9.62 GiB; up to 4.
- `2g.10gb`: 2/7 and 2/8, 9.62 GiB; up to 3.
- `3g.20gb`: 3/7 and 4/8, 19.50 GiB; up to 2.
- `4g.20gb`: 4/7 and 4/8, 19.50 GiB; 1.
- `7g.40gb`: the whole GPU, 39.25 GiB; 1.

(`1g.5gb+me` is a `1g.5gb` with the media engines, one to a GPU.) The device plugin shows MIG devices as its `migStrategy` says, default `none` (GPU Operator's chart sets `mig.strategy: single` by default). From GPU Operator's *MIG* page: `single`, where "The device plugin exposes each MIG device as an `nvidia.com/gpu` resource", and every GPU of the node must be split into one profile; or `mixed`, where each is a resource of its profile, such as `nvidia.com/mig-1g.10gb`, and a pod asks for that name.
"##,
        )
        .figure(
            fig("kgpu-share"),
            "One A100 40 GB as a model, with 40 GiB of memory, and five pods that each ask for a GPU, in this order: four sweep trials using 9 GiB each and a notebook using 3 GiB (the model's sizes). Pick how the GPU is offered: whole, time-sliced or through MPS with the **replicas** you set, or split by the **MIG layout** you pick, in the mixed strategy, where each pod takes the smallest free instance that holds it, as if it had asked for that profile. **Trial 1** can behave, leak memory (it grows until an allocation fails, while the others start), or hit a fatal GPU fault. The rules are those quoted above: time-slicing limits nothing and is one fault domain; MPS gives each client 40 ÷ replicas GiB and reports a fatal fault to every client; a MIG instance holds its own memory and its own faults.",
        )
        .goal(
            "fifth",
            "Run all five pods on the one GPU at once, with none failing.",
            fig("kgpu-share"),
            "running=5",
            &format!(
                "Time-slicing with at least 5 replicas, trial 1 behaving. All five are bound, and their memory adds up to 4 × 9 + 3 = {five_use} GiB of 40. Nothing checked that: the plugin handed out references and the pods happened to fit.
\nMPS cannot do it: with 5 replicas each client may use 40 ÷ 5 = {mps_limit} GiB, and a trial of 9 GiB fails at its limit; with 4 replicas the notebook finds none left. MIG cannot either: any four instances that hold 9 GiB take all 8 memory slices, so the notebook waits; a layout with room for it leaves a trial out. Now make trial 1 leak under time-slicing: every pod fails, because one pod's memory is everyone's."
            ),
        )
        .hint("Which way of sharing hands out more places than the GPU has, and checks no memory?")
        .goal(
            "harmless",
            "Make trial 1 hit a fatal fault, and find a way of offering the GPU in which all four trials run side by side and its crash harms no other pod.",
            fig("kgpu-share"),
            "harmless=1",
            "MIG, with either of the figure's layouts that run four trials, four `1g.10gb` or three `2g.10gb` and a `1g.10gb`: each trial has its own instance, and trial 1's fault stays in it. That is the guide's \"fault isolation\".
\nUnder time-slicing the README's own words apply: \"if one workload crashes, they all do\". Under MPS each client has its own address space, so trial 1 cannot write into another's memory, but a fatal fault \"will be reported to all the clients\" on the GPU, which must exit. A whole GPU harms no one too, but runs one trial while three wait. The tempting answer is MPS, because it does limit memory and compute: it fences how much a client takes, not what its faults do.",
        )
        .hint("Which of the four keeps faults apart, not only memory?")
        .text(
            r##"
**Which MIG layouts are legal.** An instance cannot go just anywhere. The A100 40 GB has 8 memory slices, and a profile may start only at the slices that `nvidia-smi mig -lgipp` lists. The guide's example, on an A100 (abridged: the line for profile 20, `1g.5gb+me`, is left out):

```
GPU  0 Profile ID 19 Placements: {0,1,2,3,4,5,6}:1
GPU  0 Profile ID 15 Placements: {0,2,4,6}:2
GPU  0 Profile ID 14 Placements: {0,2,4}:2
GPU  0 Profile ID  9 Placements: {0,4}:4
GPU  0 Profile ID  5 Placement : {0}:4
GPU  0 Profile ID  0 Placement : {0}:8
```

"The syntax of the placement is `{<index>}:<GPU Slice Count>`", and the IDs 19, 15, 14, 9, 5 and 0 are `1g.5gb`, `1g.10gb`, `2g.10gb`, `3g.20gb`, `4g.20gb` and `7g.40gb` in the guide's `-lgip` table. Two instances cannot share a slice. So three `2g.10gb` take slices 0 to 5 and leave 6 and 7 for one `1g.10gb` or one `1g.5gb`, never a fourth `2g.10gb`, which may not start at 6; and seven `1g.5gb` leave slice 7 unused, since none may start there. The guide also notes a known issue: "the profile ID 9 or `3g.20gb` must be specified first in order".

A layout belongs to a node, not to a pod. With GPU Operator you label the node, as its *MIG* page shows (**not run**):

```
kubectl label nodes <node-name> nvidia.com/mig.config=all-1g.10gb --overwrite
```

and the MIG manager repartitions, which "requires that no user workloads are running on the GPUs being configured". The device plugin never repartitions a GPU to fit a pod, and Slurm does not either: "Slurm expects MIG devices to already be partitioned, and does not support dynamic MIG partitioning."
"##,
        )
        .figure(
            fig("kgpu-mig"),
            "An A100 40 GB's 8 memory slices, as a model of the placement rules above. Pick a profile and press a slice to start an instance there; press an instance to remove it. The model refuses a start that `-lgipp` does not list and an instance that would share a slice, and counts the 7 compute slices used. A sweep trial needs 9 GiB (the model's size): an instance can hold one if it has at least that much memory.",
        )
        .goal(
            "fewest",
            "Partition the GPU so that the sweep's 24 trials need as few of these GPUs as possible.",
            fig("kgpu-mig"),
            &format!("fits={best}"),
            &format!(
                "{best} instances that hold a trial, so the 24 trials need {need} GPUs. Eight layouts do it, all with an instance of 2 memory slices at 0, 2, 4 and 6: each of the first three a `1g.10gb` or a `2g.10gb`, the last a `1g.10gb`. Four `1g.10gb` use 4 of the 7 compute slices; three `2g.10gb` and a `1g.10gb` use all 7, so three of its four trials run twice as fast; the fourth, on a `1g.10gb`, takes as long as before, and the GPU is held until it ends.
\nThe tempting layout is seven `1g.5gb`, the most instances a GPU has: but 4.75 GiB does not hold 9, so it serves no trial at all. A trial's memory decides the profile, and the profile's placements decide how many fit; nothing smaller than 2 memory slices holds 9 GiB, and 8 slices hold 4 of those."
            ),
        )
        .hint("Which profiles have 9 GiB or more, and how many of the smallest of them fit in 8 memory slices?")
        .about(
            "gpuhours",
            "A model of speed: a trial takes 1 hour alone on a whole A100, in which the GPU computes for 0.4 hours; given a share s of the GPU's compute it takes max(1, 0.4 ÷ s) hours. The 24 trials are time-sliced four to a GPU on 6 GPUs, each getting a quarter. How many GPU-hours does the sweep take?",
            sliced,
            0.05,
            "GPU-hours",
            &format!(
                "{sliced:.1}. Each trial gets a quarter of its GPU's time, so its 0.4 hours of computing take 0.4 ÷ 0.25 = {sliced_hours:.1} hours; 6 GPUs are held for {sliced_hours:.1} hours: 6 × {sliced_hours:.1} = {sliced:.1} GPU-hours.
\nAgainst the others, in the same model: whole GPUs, 24 GPUs for 1 hour, {whole:.0} GPU-hours; four `1g.10gb` to a GPU, each with 1/7 of the SMs, 0.4 × 7 = {mig_hours:.1} hours on 6 GPUs, {mig:.1} GPU-hours, because 3 of 7 compute slices stand idle. If you answered 6, you assumed sharing slows nothing; the model's trial computes 40% of its hour, so four of them ask 160% of one GPU. A real trial's slow-down also depends on memory bandwidth and on how often it waits, which this model leaves out.

The model does not make time-slicing the right choice. MPS with 4 replicas gives the same {sliced:.1} here, with each client held to 10 GiB and 25% of the threads (the plugin's MPS daemon sets total ÷ replicas and 100 ÷ replicas); time-slicing gets there with 36 of 40 GiB taken and nothing fencing them, so one trial that grows takes the other three down. Time-slicing also runs one context at a time, in turns, where MPS runs kernels side by side, so the model's perfect overlap flatters it. A practitioner would pick MPS or MIG for the fencing, not for the model's GPU-hours."
            ),
        )
        .hint("First the hours of one trial with a quarter of the GPU, then times the 6 GPUs held that long.")
        .text(
            r##"
**Dynamic Resource Allocation.** A device plugin gives a node one number. DRA, in the `resource.k8s.io/v1` API, describes every device instead. Four kinds of object, in the words of the 1.37 *DRA API* page:

- **ResourceSlice**: "Represents one or more resources that are attached to nodes, such as devices. Drivers create and manage ResourceSlices in the cluster." Each device has a name, **attributes** (a string, an integer, a boolean or a semantic version) and **capacities** (quantities); at most 128 devices to a slice, or 64 if any of them uses taints, counters or list attributes (`ResourceSliceMaxDevicesWithAdvancedFeatures` in `types.go`).
- **DeviceClass**: "Defines a category of devices that can be claimed", by CEL selectors; the driver's installer or an administrator writes it.
- **ResourceClaim**: "Describes a request for access to attached resources, such as devices, in the cluster": a DeviceClass, a count, and selectors of its own.
- **ResourceClaimTemplate**: from which Kubernetes makes "per-Pod ResourceClaims for a workload"; "When the Pod terminates, Kubernetes deletes the corresponding ResourceClaim."

NVIDIA's DRA driver for GPUs (v0.5.1; since v0.4.0 it is developed under Kubernetes SIGs as `kubernetes-sigs/dra-driver-nvidia-gpu`, and the old `NVIDIA/k8s-dra-driver-gpu` redirects there) publishes each GPU as a device named `gpu-<minor>`, with attributes such as `type`, `uuid`, `productName`, `brand`, `architecture` (`Ampere`, `Ada Lovelace`, `Hopper` and so on, from go-nvlib's `GetArchitectureAsString`), `cudaComputeCapability` and `driverVersion`, and a capacity `memory`, the total NVML reports, in bytes, all under its driver name `gpu.nvidia.com` (`deviceinfo.go`, `partitions.go`). Its Helm chart installs this class (the template, rendered for the `v1` API):

```yaml
apiVersion: resource.k8s.io/v1
kind: DeviceClass
metadata:
  name: gpu.nvidia.com
spec:
  selectors:
  - cel:
      expression: "device.driver == 'gpu.nvidia.com' && device.attributes['gpu.nvidia.com'].type == 'gpu'"
  extendedResourceName: nvidia.com/gpu
```

A claim template for a trial that wants a Hopper GPU with 80 GB, and the pod that uses it (mine, in the form of the driver's example `gpu-test1.yaml`; `compareTo(quantity(...))` is the form the API's comments give for a capacity; **not run**). An "80 GB" H100 reports a little under 80 GiB: `nvidia-smi` shows 81559 MiB, about 79.6 GiB, for each NVIDIA H100 80GB HBM3 in the output Nebius publishes in its `nebius-solutions-library`. A selector of `80Gi` could match no H100 at all, so leave room, as here, or select on `productName`:

```yaml
apiVersion: resource.k8s.io/v1
kind: ResourceClaimTemplate
metadata:
  name: big-gpu
spec:
  spec:
    devices:
      requests:
      - name: gpu
        exactly:
          deviceClassName: gpu.nvidia.com
          count: 1
          selectors:
          - cel:
              expression: |-
                device.attributes["gpu.nvidia.com"].architecture == "Hopper" &&
                device.capacity["gpu.nvidia.com"].memory.compareTo(quantity("79Gi")) >= 0
---
apiVersion: v1
kind: Pod
metadata:
  name: sweep-trial-7
spec:
  restartPolicy: Never
  containers:
  - name: trial
    image: registry.example.eu/sweep:2.1
    resources:
      claims:
      - name: gpu
  resourceClaims:
  - name: gpu
    resourceClaimTemplateName: big-gpu
```
"##,
        )
        .text(
            r##"
**How a claim is allocated.** The scheduler does it, while it places the pod (*How DRA works*): for each node it looks for devices in ResourceSlices the node can reach that are not allocated and that pass the class's selectors and the claim's; "The scheduler uses a first-fit strategy and evaluates pools and ResourceSlices in lexicographical order by their names"; it writes the allocation into the claim's status and places the pod "on a node that can access the allocated resource". The kubelet there then has the driver prepare the device. In the source (`pools_incubating.go`, `allocator_incubating.go`) pools are sorted by ID and a pool's slices by name, the devices of a slice are tried in the slice's own order, and when a later request cannot be met the allocator backtracks: "The first full solution is chosen." One limit, from the limitations on the *Dynamic Resource Allocation* page: "The Kubernetes scheduler doesn't support preemption for DRA resources."

DRA itself is GA since 1.34: in `kube_features.go` the gate `DynamicResourceAllocation` is GA in 1.34 and locked on in 1.35. (The concept page says "Stable since Kubernetes v1.35"; the source is followed here.) The stages of its other features in 1.37, from the same file:

- **Extended resources backed by DRA** (`DRAExtendedResource`): GA in 1.37. The DRA post of 3 September 2026: "An extended resource name can be set directly on a DeviceClass, and Pods requesting it get matched to a device through DRA with no ResourceClaim needed on the workload's part." With NVIDIA's class above, on nodes where no device plugin advertises `nvidia.com/gpu`, the first pod of this lesson, `limits: {nvidia.com/gpu: 1}`, is served by DRA. (The post dates its Alpha to 1.35; the source says 1.34.)
- **Prioritized list** (`firstAvailable`, `DRAPrioritizedList`) and **admin access** (`DRAAdminAccess`): GA since 1.36.
- **Device taints and tolerations** (`DRADeviceTaints`): GA in 1.37.
- **Partitionable devices** (`DRAPartitionableDevices`), **consumable capacity** (`DRAConsumableCapacity`) and **device binding conditions** (`DRADeviceBindingConditions`): Beta since 1.36, on by default.
- **Device compatibility groups** and **optional node operations**: Alpha in 1.37, off.

NVIDIA's driver: its tags jump from v25.12.0 to v0.4.0, where the project "updates the versioning scheme to Semantic Versioning (SemVer), starting at v0.4.0". The v25.12.0 notes say it "marks the general availability of the GPU allocation plugin"; the README at v0.5.1 still says GPU allocation features "are not yet officially supported" and that the plugin "is currently disabled by default in the Helm chart", while the chart's `values.yaml` at the same tag has `resources.gpus.enabled: true`. The chart, which is what installs, is followed here: at v0.5.1 the GPU plugin is on.
"##,
        )
        .figure(
            fig("kgpu-dra"),
            "Three nodes' ResourceSlices as a model: `node-a` with four A100 40 GB (Ampere, memory 39.5Gi), `node-b` with four H100 80 GB (Hopper, 79.6Gi), `node-c` with four L40S (Ada Lovelace, 44.9Gi); one of node-a's GPUs and two of node-b's are already allocated to other claims. The architectures are the strings the driver publishes; the capacities are the model's, a little under each card's nominal size, as NVML reports it. Set the claim's selectors and its count: each device shows whether it matches and is free, and each node whether it can take the pod and which devices first-fit would give it (the model has one slice per node and tries its devices in name order). **As an extended resource** writes the same count as `nvidia.com/gpu` in the pod's limits instead, served through the class's `extendedResourceName`, which has no selectors of the pod's.",
        )
        .goal(
            "onenode",
            "Write a claim that only one of the three nodes can satisfy.",
            fig("kgpu-dra"),
            "feasible=1&ext=0",
            "Several do. Memory of at least 79Gi, or architecture Hopper, leaves `node-b`, with 2 free H100s; Ampere leaves `node-a`, Ada Lovelace `node-c`; a count of 4 leaves `node-c`, the only node with four free GPUs, as long as its L40S pass the selectors.
\nNow tick **As an extended resource**: a count of 4 still gives `node-c`, but nothing else narrows it. `nvidia.com/gpu: 1` matches every GPU of the class on all three nodes, so the H100 the trial needed is one choice among three nodes. The extended-resource form is there so that old pods keep working; a claim is how a pod says which device.",
        )
        .hint("Start from an attribute that only one node's GPUs have, or a count only one node has free.")
        .text(
            r##"
**Where the GPUs are.** The weekly fine-tune wants 4 GPUs on one node, and close together: *All-reduce and the network under it* in *Distributed training* shows that every step's all-reduce waits for its slowest link, and *More than one GPU in a machine* in *GPUs* compares NVLink with PCIe. What does each scheduler know?

- kube-scheduler with a device plugin knows a count per node, `nvidia.com/gpu: 4`, and nothing about which GPU is linked to which. A pod is on one node, so its 4 GPUs are on one node, and that is all. The *Topology Manager* page lists it among the known limitations: "The scheduler is not topology-aware, so it is possible to be scheduled on a node and then fail on the node due to the Topology Manager." The Topology Manager is the kubelet's: with policy `single-numa-node` it admits a pod only if its CPUs and devices can share a NUMA node, by the NUMA nodes plugins report; if not, the pod ends `Terminated` "with a pod admission failure", and "the Kubernetes scheduler will **not** attempt to reschedule the pod". Under the default scope, `container`, it aligns each container on its own; `topologyManagerScope: pod` aligns the whole pod. On the node, the kubelet asks the plugin's `GetPreferredAllocation` which free GPUs to give; NVIDIA's plugin picks the best-linked set (`gpuallocator.NewBestEffortPolicy()`, in `alignedAlloc`), but only after the scheduler has chosen the node on counts alone.
- With DRA, topology can be an attribute. Standard ones live under `resource.kubernetes.io/`: `pcieRoot`, `pciBusID` and `numaNode` (`deviceattribute/attribute.go`), which NVIDIA's driver adds to a GPU when it can read them. A claim's `constraints` with `matchAttribute: resource.kubernetes.io/pcieRoot` "requires that all devices in question have this attribute and that its type and value are the same across those devices", checked while the scheduler allocates.
- Slurm 26.11 knows links: gres.conf's `Links=` "lists, for one device, how many connections it has to every other device", and `AutoDetect` fills it in. By default "Links are a preference"; `--gres-flags=enforce-links` makes them a rule: "Every device the job is given on a node must be linked to every other device the same request gives it there."

Then there is where kube-scheduler puts the pods that need only one GPU. By default NodeResourcesFit scores `cpu` and `memory` alone (`defaultResourceSpec` in `defaults.go`), and `resource_allocation.go` scores an extended resource only if it is in that list and the pod asks for it. The sweep's trials are spread by CPU and memory, and each GPU node keeps fewer than four GPUs free. The *Resource Bin Packing* page's form, with the GPU added (mine, **not run**):

```yaml
apiVersion: kubescheduler.config.k8s.io/v1
kind: KubeSchedulerConfiguration
profiles:
- pluginConfig:
  - args:
      scoringStrategy:
        resources:
        - name: cpu
          weight: 1
        - name: memory
          weight: 1
        - name: nvidia.com/gpu
          weight: 3
        type: MostAllocated
    name: NodeResourcesFit
```

`MostAllocated` scores each resource `requested × 100 / allocatable`, the pod included, and takes the weighted average: the fuller node wins.
"##,
        )
        .figure(
            fig("kgpu-pack"),
            "Four GPU nodes as a model, `gpu-1` to `gpu-4`, each with 64 CPUs, 512 GiB and 4 GPUs. **Schedule a trial** places a sweep trial (8 CPUs, 64 GiB, 1 GPU); **Schedule the fine-tune** tries the weekly fine-tune (32 CPUs, 256 GiB, 4 GPUs). A node's score is NodeResourcesFit plus BalancedAllocation as the `v1.37.4` source computes them, under the default `LeastAllocated` over CPU and memory, or under `MostAllocated` with `nvidia.com/gpu` at weight 3. Every other plugin gives every node the same here (TaintToleration 300 on each, with no taints; no affinities; the image already on every node), so the panels show only the two that differ. On a tie the model takes the first node; in the source it goes to whichever node the score heap yields first. A pending pod's message leaves out what preemption found.",
        )
        .goal(
            "blocked",
            "With as few trials as possible, leave no node with 4 free GPUs, so that the fine-tune cannot start.",
            fig("kgpu-pack"),
            &format!("blocked=1&trials={spread}"),
            &format!(
                "{spread} trials, under the default scoring. The first goes to `gpu-1` (every node scores {lf}, plus TaintToleration's 300, the same on every node: a tie, which the model gives to the first node); `gpu-1` is then fuller, so the second scores {ls} there and {lf} elsewhere and goes to `gpu-2`, and so on: one trial on each node. 12 GPUs are free, and the fine-tune gets `0/4 nodes are available: 4 Insufficient nvidia.com/gpu.` (a real event goes on with what preemption found).
\nNo scoring could do it with fewer, since each node must lose a GPU. The default did not err by its rules: it spreads CPU and memory, which is what `LeastAllocated` is for, and it does not see the GPUs at all.",
                lf = least_first.2,
                ls = least_second.2,
            ),
        )
        .hint("The default scores CPU and memory only. Where does each next trial go?")
        .number(
            "packed",
            "Switch to `MostAllocated` with the GPU at weight 3, and start again. How many trials can you schedule and still be able to start the fine-tune afterwards?",
            f64::from(packed),
            "trials",
            &format!(
                "{packed}. The first trial ties at {mf} on every node and goes to `gpu-1`; the second scores {ms} there and {mf} elsewhere, so it joins the first, and `gpu-1` fills to 4 GPUs. Then `gpu-2`, then `gpu-3`: 12 trials leave `gpu-4` whole, and only the 13th breaks it.
\nUnder the default it is {spread_free}: three trials leave one node whole. Packing is a choice with a cost of its own: a node holding four trials is lost whole if it fails. And it only holds while trials start in order; as they end at different times, the free GPUs scatter again, and keeping room for big jobs over time is the business of the next lesson's batch systems.",
                mf = first.2,
                ms = second.2,
                spread_free = spread - 1,
            ),
        )
        .hint("Under MostAllocated with the GPU weighted, the fullest node that still has a GPU wins. How many nodes fill before the last is touched?")
        .text(
            r##"
**The same on Slurm, on your laptops.** The cluster's two GPUs are GRES: `slurm.conf` has `GresTypes=gpu` and `Gres=gpu:1` on the node lines of laptopone and laptoptwo, each of those has the one line `Name=gpu File=/dev/nvidia0` in its `gres.conf`, and `cgroup.conf` has `ConstrainDevices=yes`. Slurm 25.11.2 (the lessons are written against 26.11), 10 December 2026, as the user `learn` on laptopthree:

```
$ sinfo -N -o "%N %G %T"
NODELIST GRES STATE
laptopone gpu:1 idle
laptopthree (null) idle
laptoptwo gpu:1 idle
```

Two jobs for laptoptwo's one GPU, and between them a job that needs no GPU:

```
$ sbatch -p lab -A lab -w laptoptwo --gres=gpu:1 --mem=500M -t 2 -J gpuA -o /dev/null --wrap "sleep 30"
Submitted batch job 16
$ sbatch -p lab -A lab -w laptoptwo --mem=500M -t 2 -J cpuC -o /dev/null --wrap "sleep 20"
Submitted batch job 17
$ sbatch -p lab -A lab -w laptoptwo --gres=gpu:1 --mem=500M -t 2 -J gpuB -o /dev/null --wrap "sleep 5"
Submitted batch job 18
$ squeue -o "%.6i %.6j %.2t %.10M %.12R %b"
 JOBID   NAME ST       TIME NODELIST(REASON) TRES_PER_NODE
    18   gpuB PD       0:00  (Resources) gres/gpu:1
    17   cpuC  R       0:02    laptoptwo N/A
    16   gpuA  R       0:03    laptoptwo gres/gpu:1
$ scontrol show node laptoptwo | grep AllocTRES
   AllocTRES=cpu=4,mem=1000M,gres/gpu=1
```

`sacct` afterwards: job 16 ran from 00:32:54 to 00:33:25 and job 18 started at 00:33:25, the second the GPU came free. A minute earlier, in the other order (jobs 13 to 15: GPU, GPU, then the job without a GPU), the job without a GPU was held too, with the reason `ReqNodeNotAvail,_May_be_reserved_for_other_job`, until the second GPU job ran. My reading, not checked further: the pending GPU job had a reservation on laptoptwo, and backfill reserves whole nodes (*Priority, fair share and backfill*). Order matters. Then one job on both laptops:

```
$ srun -p lab -A lab --gpus=2 --mem=500M -t 1 -l bash -c "hostname; echo CUDA_VISIBLE_DEVICES=\$CUDA_VISIBLE_DEVICES"
srun: job 21 queued and waiting for resources
srun: job 21 has been allocated resources
0: laptopone
0: CUDA_VISIBLE_DEVICES=0
1: laptoptwo
1: CUDA_VISIBLE_DEVICES=0
```

`--gpus` counts "GPUs required per job", so Slurm took one on each node; `sacct` recorded `gres/gpu=2` across `node=2`. `CUDA_VISIBLE_DEVICES` is 0 on both because it counts the devices the step can see from 0 (`gres.html`: "the first GPU device visible to the job"). Each laptop's only GPU is device 0 anyway; with `ConstrainDevices`, a step given `/dev/nvidia1` would see 0 too. Asking for `--gres=gpu:2` on laptopone, or `--gpus=3` in all, was refused at once: `srun: error: Unable to allocate resources: Requested node configuration is not available`.
"##,
        )
        .text(
            r##"
**Slurm's GRES and Kubernetes' two ways, side by side.**

1. **What is counted.** Slurm: a GRES named in `slurm.conf` (`Gres=gpu:4`), its devices in `gres.conf`. Device plugin: a count the plugin reports, `nvidia.com/gpu: 4`. DRA: each device, with attributes and capacities, in ResourceSlices.
2. **Asking.** Slurm: `--gres=gpu:1`, `--gpus-per-node`, `--gpus`, or a type, `--gres=gpu:a100:1`. Device plugin: `limits: {nvidia.com/gpu: 1}`. DRA: a claim with a count and CEL selectors.
3. **Choosing a kind.** Slurm: a GRES type, a name the site gives. Device plugin: node labels from GPU Feature Discovery and a `nodeSelector`. DRA: any attribute the driver publishes.
4. **Spanning nodes.** Slurm: a job's `--gpus=2` can be one GPU on each of two nodes, as on your laptops. Kubernetes: a pod is on one node; more nodes means more pods.
5. **Fencing.** Slurm: the device cgroup (`ConstrainDevices`), and `CUDA_VISIBLE_DEVICES` from 0. Device plugin: `Allocate`'s answer: `NVIDIA_VISIBLE_DEVICES` for the toolkit when the plugin runs on its own, CDI device names under GPU Operator. DRA: the driver prepares the device for the container.
6. **Sharing.** Slurm: shards, MPS as a GRES, and MIG instances as typed GPUs (*Resources*). Device plugin: time-slicing or MPS replicas, MIG by strategy. DRA: partitionable devices and consumable capacity, Beta in 1.37.
7. **Topology.** Slurm: `Cores=` and `Links=` in `gres.conf`, `--gres-flags=enforce-links`. kube-scheduler: none; the NVIDIA device plugin prefers linked GPUs within the node, through `GetPreferredAllocation`, once the node is chosen; the kubelet's Topology Manager may refuse a pod after it is placed; DRA can match attributes such as `pcieRoot`.
8. **An impossible request.** Slurm refuses it at submission. Kubernetes accepts the pod, and it stays Pending.
9. **Records.** Slurm: `sacct`'s `AllocTRES` with `gres/gpu=1`, for GPU-hours and fair share. Kubernetes keeps no usage history of its own.

Not run on the laptops, because the cluster is set up without them and its configuration is not this lesson's to change: shards, MPS, typed GRES and `Links=`. Each is a line or two of `slurm.conf` and `gres.conf`, which the lab of this course sets up.
"##,
        )
        .multi(
            "slurmgres",
            "From the runs on your laptops and the comparison above, tick every statement that holds.",
            &[
                "Job 18's reason `Resources` was the GPU: job 17, asking for the same CPUs and memory and no GPU, started on that node meanwhile.",
                "`CUDA_VISIBLE_DEVICES=0` in both tasks of job 21 shows that the two tasks shared one physical GPU.",
                "A job with `--gpus=2` and no node count was given one GPU on each laptop.",
                "kube-scheduler, like Slurm 26.11 with `Links=`, prefers GPUs joined by NVLink when it places a pod that asks for 4.",
                "Both Slurm and Kubernetes refuse at once a request that no node could ever meet.",
            ],
            &[0, 2],
            "The first and the third. Job 17, submitted while job 16 ran and before job 18, had nothing to wait for, and job 18 had only the GPU to wait for (in the other order a job without a GPU was held too, as the run shows); `--gpus` is per job, and Slurm spread it over two nodes, as `sacct`'s `node=2` shows.
\nThe second misreads the numbering: each task's step sees only its own node's GPU, and Slurm numbers what a step sees from 0, so two different GPUs on two machines are both 0. The fourth is the scheduler's blind spot: it knows a count per node, not links; NVIDIA's device plugin may prefer linked GPUs, but only on the node the scheduler has already chosen. The fifth holds for Slurm only: a pod asking for more GPUs than any node has is stored and waits, `Insufficient nvidia.com/gpu`, until a node like that joins.",
        )
        .hint("Check each against the output: what ran when, and on which node.")
        .text(
            "**What you can do now**

- Say how a device plugin registers, what it advertises and what `Allocate` does, and write a pod that asks for a GPU within the rules.
- Name the NVIDIA stack on a node and install it with GPU Operator.
- Configure time-slicing or MPS, compute what a node then advertises, and say what each isolates: memory, compute, faults.
- Lay out MIG instances that are legal on an A100 40 GB, and count the GPUs a sweep needs.
- Write a DeviceClass, a ResourceClaimTemplate and a pod for DRA, predict which nodes can take it, and name each DRA feature's stage in 1.37.
- Say what kube-scheduler knows of GPU topology, and pack a node's GPUs with `MostAllocated`.
- Ask Slurm for GPUs on your own cluster, read why a GPU job waits, and set GRES beside Kubernetes' two ways.

Next: queues and quotas on Kubernetes, with Kueue and Volcano.",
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
fn is(want: &str, have: usize) -> bool {
    want.parse::<usize>().is_ok_and(|w| w == have)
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

/// GiB with up to two decimals, as `-lgip` prints them: "9.62", "40".
fn gib(value: f64) -> String {
    if (value - value.round()).abs() < 1e-9 {
        format!("{value:.0}")
    } else {
        let two = format!("{value:.2}");
        two.trim_end_matches('0').to_owned()
    }
}

// MIG on an A100 40 GB.

/// A MIG profile of the A100-SXM4-40GB, from the MIG user guide.
#[derive(Clone, Copy, Debug)]
struct Profile {
    name: &'static str,
    /// Compute slices, of 7.
    compute: usize,
    /// Memory slices, of 8.
    slices: usize,
    /// Memory in GiB, as `nvidia-smi mig -lgip` gives it.
    gib: f64,
    /// The slices it may start at, as `nvidia-smi mig -lgipp` gives them.
    starts: &'static [usize],
}

const PROFILES: [Profile; 6] = [
    Profile {
        name: "1g.5gb",
        compute: 1,
        slices: 1,
        gib: 4.75,
        starts: &[0, 1, 2, 3, 4, 5, 6],
    },
    Profile {
        name: "1g.10gb",
        compute: 1,
        slices: 2,
        gib: 9.62,
        starts: &[0, 2, 4, 6],
    },
    Profile {
        name: "2g.10gb",
        compute: 2,
        slices: 2,
        gib: 9.62,
        starts: &[0, 2, 4],
    },
    Profile {
        name: "3g.20gb",
        compute: 3,
        slices: 4,
        gib: 19.5,
        starts: &[0, 4],
    },
    Profile {
        name: "4g.20gb",
        compute: 4,
        slices: 4,
        gib: 19.5,
        starts: &[0],
    },
    Profile {
        name: "7g.40gb",
        compute: 7,
        slices: 8,
        gib: 39.25,
        starts: &[0],
    },
];

const MEMORY_SLICES: usize = 8;
const COMPUTE_SLICES: usize = 7;

/// A sweep trial's GPU memory, in GiB (the model's).
const TRIAL_GIB: f64 = 9.0;

/// An instance: a profile at a start slice.
type Instance = (usize, usize);

/// Why `(profile, start)` cannot join `layout`, if it cannot.
fn refusal(layout: &[Instance], profile: usize, start: usize) -> Option<String> {
    let p = PROFILES[profile];
    if !p.starts.contains(&start) {
        let list: Vec<String> = p.starts.iter().map(ToString::to_string).collect();
        return Some(format!(
            "{} cannot start at slice {start}: its placements are {}.",
            p.name,
            list.join(", ")
        ));
    }
    let end = start + p.slices;
    for &(q, s) in layout {
        let qe = s + PROFILES[q].slices;
        if start < qe && s < end {
            return Some(format!(
                "{} at slice {start} would share slices with {} at {}.",
                p.name, PROFILES[q].name, s
            ));
        }
    }
    None
}

/// Instances of `layout` that hold a trial of `need` GiB.
fn holding(layout: &[Instance], need: f64) -> usize {
    layout
        .iter()
        .filter(|(p, _)| PROFILES[*p].gib >= need)
        .count()
}

fn compute_used(layout: &[Instance]) -> usize {
    layout.iter().map(|(p, _)| PROFILES[*p].compute).sum()
}

/// Every legal layout, built instance by instance in slice order.
fn all_layouts() -> Vec<Vec<Instance>> {
    fn grow(from: usize, layout: &mut Vec<Instance>, out: &mut Vec<Vec<Instance>>) {
        out.push(layout.clone());
        for start in from..MEMORY_SLICES {
            for (p, profile) in PROFILES.iter().enumerate() {
                if refusal(layout, p, start).is_none() {
                    layout.push((p, start));
                    grow(start + profile.slices, layout, out);
                    layout.pop();
                }
            }
        }
    }
    let mut out = Vec::new();
    grow(0, &mut Vec::new(), &mut out);
    out
}

/// The most instances that hold a trial, over every legal layout.
fn best_fits() -> usize {
    all_layouts()
        .iter()
        .map(|l| holding(l, TRIAL_GIB))
        .max()
        .unwrap_or(0)
}

// The model of speed.

/// Hours a trial takes with a share `s` of a GPU's compute: it computes
/// for 0.4 hours of a whole GPU and takes at least 1 hour.
fn trial_hours(s: f64) -> f64 {
    (0.4 / s).max(1.0)
}

/// GPU-hours of the 24 trials, `per_gpu` to a GPU, each with share `s`.
#[allow(clippy::cast_precision_loss)]
fn sweep_gpu_hours(per_gpu: usize, s: f64) -> f64 {
    24_usize.div_ceil(per_gpu) as f64 * trial_hours(s)
}

// One GPU, five pods.

/// The A100 40 GB's memory, in GiB (the model's).
const GPU_GIB: f64 = 40.0;

#[derive(Clone, Copy, Debug)]
struct PodDef {
    name: &'static str,
    uses: f64,
}

const PODS: [PodDef; 5] = [
    PodDef {
        name: "trial-1",
        uses: TRIAL_GIB,
    },
    PodDef {
        name: "trial-2",
        uses: TRIAL_GIB,
    },
    PodDef {
        name: "trial-3",
        uses: TRIAL_GIB,
    },
    PodDef {
        name: "trial-4",
        uses: TRIAL_GIB,
    },
    PodDef {
        name: "notebook",
        uses: 3.0,
    },
];

const MODES: [&str; 4] = ["whole GPU", "time-slicing", "MPS", "MIG"];
const FAULTS: [&str; 3] = ["behaves", "leaks memory", "fatal fault"];
const FAULTS_SAID: [&str; 3] = ["behaves", "leaks memory", "hits a fatal fault"];

/// The MIG layouts the figure offers, all legal.
const LAYOUTS: [(&str, &[Instance]); 6] = [
    (
        "7 × 1g.5gb",
        &[(0, 0), (0, 1), (0, 2), (0, 3), (0, 4), (0, 5), (0, 6)],
    ),
    ("4 × 1g.10gb", &[(1, 0), (1, 2), (1, 4), (1, 6)]),
    ("3 × 2g.10gb + 1g.10gb", &[(2, 0), (2, 2), (2, 4), (1, 6)]),
    ("3 × 2g.10gb + 1g.5gb", &[(2, 0), (2, 2), (2, 4), (0, 6)]),
    ("4g.20gb + 3g.20gb", &[(4, 0), (3, 4)]),
    ("1 × 7g.40gb", &[(5, 0)]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Whole,
    Slicing,
    Mps,
    Mig,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    Leak,
    Crash,
}

/// What became of a pod.
#[derive(Clone, Debug, PartialEq)]
enum Fate {
    Pending(&'static str),
    Running,
    /// Failed by its own doing.
    Failed(&'static str),
    /// Failed because of another pod.
    Harmed(&'static str),
}

#[derive(Clone, Debug)]
struct PodOutcome {
    /// The memory it may use, when placed.
    limit: Option<f64>,
    /// The MIG instance it holds.
    instance: Option<usize>,
    fate: Fate,
}

/// The five pods under `mode`, `replicas`, MIG `layout` and `fault`.
fn outcome(mode: Mode, replicas: usize, layout: usize, fault: Fault) -> Vec<PodOutcome> {
    let mut out: Vec<PodOutcome> = PODS
        .iter()
        .map(|_| PodOutcome {
            limit: None,
            instance: None,
            fate: Fate::Pending("no GPU left"),
        })
        .collect();
    match mode {
        Mode::Whole | Mode::Slicing | Mode::Mps => {
            let places = if mode == Mode::Whole { 1 } else { replicas };
            #[allow(clippy::cast_precision_loss)]
            let limit = if mode == Mode::Mps {
                GPU_GIB / replicas as f64
            } else {
                GPU_GIB
            };
            for (i, o) in out.iter_mut().enumerate().take(places) {
                o.limit = Some(limit);
                o.fate = Fate::Running;
                if mode == Mode::Mps && PODS[i].uses > limit {
                    o.fate = Fate::Failed("over its MPS limit");
                }
            }
            if mode == Mode::Slicing {
                // Memory is taken in order, trial-1 first; a leak takes it all.
                let mut free = GPU_GIB;
                for (i, o) in out.iter_mut().enumerate().take(places) {
                    let want = if i == 0 && fault == Fault::Leak {
                        free
                    } else {
                        PODS[i].uses
                    };
                    if want > free + 1e-9 || (i > 0 && free < 1e-9) {
                        o.fate = if fault == Fault::Leak {
                            Fate::Harmed("trial-1 took the memory")
                        } else {
                            Fate::Failed("GPU memory full")
                        };
                    } else {
                        free -= want;
                    }
                }
            }
        }
        Mode::Mig => {
            let instances = LAYOUTS[layout].1;
            let mut taken = vec![false; instances.len()];
            for (i, o) in out.iter_mut().enumerate() {
                let best = (0..instances.len())
                    .filter(|k| !taken[*k] && PROFILES[instances[*k].0].gib >= PODS[i].uses)
                    .min_by(|a, b| {
                        PROFILES[instances[*a].0]
                            .gib
                            .total_cmp(&PROFILES[instances[*b].0].gib)
                    });
                match best {
                    Some(k) => {
                        taken[k] = true;
                        o.instance = Some(k);
                        o.limit = Some(PROFILES[instances[k].0].gib);
                        o.fate = Fate::Running;
                    }
                    None => o.fate = Fate::Pending("no instance holds it"),
                }
            }
        }
    }
    // Trial 1's misbehaviour, if it runs at all.
    if out[0].fate == Fate::Running {
        match fault {
            Fault::None => {}
            Fault::Leak => out[0].fate = Fate::Failed("its leak hit the limit"),
            Fault::Crash => {
                out[0].fate = Fate::Failed("its own fatal fault");
                if matches!(mode, Mode::Slicing | Mode::Mps) {
                    for o in out.iter_mut().skip(1) {
                        if o.fate == Fate::Running {
                            o.fate = Fate::Harmed("trial-1's fault");
                        }
                    }
                }
            }
        }
    }
    out
}

/// One GPU offered to five pods in four ways.
#[derive(Clone, Debug)]
pub struct Share {
    mode: Mode,
    replicas: usize,
    layout: usize,
    fault: Fault,
}

impl Share {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            mode: Mode::Whole,
            replicas: 4,
            layout: 1,
            fault: Fault::None,
        }
    }

    fn pods(&self) -> Vec<PodOutcome> {
        outcome(self.mode, self.replicas, self.layout, self.fault)
    }

    fn count(&self, f: impl Fn(&Fate) -> bool) -> usize {
        self.pods().iter().filter(|o| f(&o.fate)).count()
    }

    fn running(&self) -> usize {
        self.count(|f| *f == Fate::Running)
    }

    fn harmed(&self) -> usize {
        self.count(|f| matches!(f, Fate::Harmed(_)))
    }

    fn placed(&self) -> usize {
        self.count(|f| !matches!(f, Fate::Pending(_)))
    }

    /// Trial 1 crashed on its own fault, and trials 2 to 4 run on.
    fn harmless(&self) -> bool {
        let pods = self.pods();
        pods[0].fate == Fate::Failed("its own fatal fault")
            && pods[1..4].iter().all(|o| o.fate == Fate::Running)
    }

    /// What the node advertises.
    fn advertised(&self) -> String {
        match self.mode {
            Mode::Whole => "nvidia.com/gpu: 1".to_owned(),
            Mode::Slicing | Mode::Mps => format!("nvidia.com/gpu: {}", self.replicas),
            Mode::Mig => {
                let mut counts: Vec<(usize, usize)> = Vec::new();
                for &(p, _) in LAYOUTS[self.layout].1 {
                    match counts.iter_mut().find(|(q, _)| *q == p) {
                        Some(c) => c.1 += 1,
                        None => counts.push((p, 1)),
                    }
                }
                counts
                    .iter()
                    .map(|(p, n)| format!("nvidia.com/mig-{}: {n}", PROFILES[*p].name))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
    }

    fn how(&self) -> String {
        match self.mode {
            Mode::Whole => "a whole GPU".to_owned(),
            Mode::Slicing => format!("time-slicing with {} replicas", self.replicas),
            Mode::Mps => format!("MPS with {} replicas", self.replicas),
            Mode::Mig => format!("MIG as {}", LAYOUTS[self.layout].0),
        }
    }
}

fn fate_text(f: &Fate) -> String {
    match f {
        Fate::Pending(why) => format!("pending: {why}"),
        Fate::Running => "running".to_owned(),
        Fate::Failed(why) => format!("failed: {why}"),
        Fate::Harmed(why) => format!("failed: {why}"),
    }
}

impl Figure for Share {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let pods = self.pods();
        svg.text(
            (4.0, 12.0),
            "lf-small lf-bold",
            "A100 40 GB, 40 GiB of memory",
        );
        svg.text(
            (396.0, 12.0),
            "lf-end lf-small lf-muted",
            &format!("offered as {}", MODES[self.mode as usize]),
        );
        let (x0, w) = (4.0, 392.0);
        svg.rect((x0, 22.0, w, 44.0), 4.0, "lf-box");
        if self.mode == Mode::Mig {
            let per = w / MEMORY_SLICES as f64;
            for (k, &(p, s)) in LAYOUTS[self.layout].1.iter().enumerate() {
                let x = x0 + per * s as f64 + 2.0;
                let ww = per * PROFILES[p].slices as f64 - 4.0;
                let who = pods
                    .iter()
                    .enumerate()
                    .find(|(_, o)| o.instance == Some(k))
                    .map(|(i, o)| (PODS[i].name, &o.fate));
                let class = match who {
                    Some((_, Fate::Running)) => "lf-c1",
                    Some(_) => "lf-fill-bad",
                    None => "lf-soft",
                };
                svg.rect((x, 25.0, ww, 38.0), 3.0, class);
                let short = PROFILES[p].name.split('.').next().unwrap_or("");
                svg.text((x + ww / 2.0, 40.0), "lf-mid lf-tiny lf-bold", short);
                let label = who.map_or("free", |(n, _)| n.trim_start_matches("trial-"));
                svg.text((x + ww / 2.0, 55.0), "lf-mid lf-tiny", label);
            }
        } else {
            // Memory taken, in order, scaled to the bar.
            let scale = w / GPU_GIB;
            let mut at = x0;
            let mut free = GPU_GIB;
            for (i, o) in pods.iter().enumerate() {
                if matches!(o.fate, Fate::Pending(_) | Fate::Harmed(_)) {
                    continue;
                }
                if self.mode == Mode::Mps && matches!(o.fate, Fate::Failed("over its MPS limit")) {
                    continue;
                }
                let used = if i == 0 && self.fault == Fault::Leak {
                    o.limit.unwrap_or(GPU_GIB).min(free)
                } else {
                    PODS[i].uses.min(free)
                };
                if used <= 0.0 {
                    continue;
                }
                free -= used;
                let ww = used * scale;
                let class = if o.fate == Fate::Running {
                    "lf-c1"
                } else {
                    "lf-fill-bad"
                };
                svg.rect((at + 1.0, 25.0, ww - 2.0, 38.0), 3.0, class);
                let name = if PODS[i].name == "notebook" {
                    "nb".to_owned()
                } else {
                    PODS[i].name.trim_start_matches("trial-").to_owned()
                };
                svg.text((at + ww / 2.0, 40.0), "lf-mid lf-tiny lf-bold", &name);
                svg.text(
                    (at + ww / 2.0, 55.0),
                    "lf-mid lf-tiny",
                    &format!("{} GiB", gib(used)),
                );
                at += ww;
            }
            if free > 0.5 {
                svg.text(
                    (at + (x0 + w - at) / 2.0, 47.0),
                    "lf-mid lf-tiny lf-muted",
                    &format!("{} GiB free", gib(free)),
                );
            }
        }
        svg.text(
            (4.0, 82.0),
            "lf-tiny",
            &format!("The node advertises {}", self.advertised()),
        );
        for (i, o) in pods.iter().enumerate() {
            let y = 92.0 + 34.0 * i as f64;
            let class = match o.fate {
                Fate::Running => "lf-box",
                Fate::Pending(_) => "lf-soft",
                Fate::Failed(_) | Fate::Harmed(_) => "lf-fill-bad",
            };
            svg.rect((4.0, y, 392.0, 30.0), 4.0, class);
            svg.text((12.0, y + 19.0), "lf-small lf-bold", PODS[i].name);
            svg.text(
                (80.0, y + 13.0),
                "lf-tiny",
                &format!("uses {} GiB", gib(PODS[i].uses)),
            );
            svg.text(
                (80.0, y + 25.0),
                "lf-tiny lf-muted",
                &match o.limit {
                    Some(l) => format!("may use {} GiB", gib(l)),
                    None => "not placed".to_owned(),
                },
            );
            svg.text((180.0, y + 19.0), "lf-small", &fate_text(&o.fate));
        }
        let summary = format!(
            "{} of 5 pods placed, {} running; {}.",
            self.placed(),
            self.running(),
            match self.harmed() {
                0 => "no pod failed because of another".to_owned(),
                1 => "1 pod failed because of trial-1".to_owned(),
                n => format!("{n} pods failed because of trial-1"),
            }
        );
        for (k, line) in wrap(&summary, 64).iter().take(2).enumerate() {
            svg.text((4.0, 280.0 + 14.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = LAYOUTS.iter().map(|(n, _)| *n).collect();
        vec![
            pick("mode", "Offered as", &MODES, self.mode as usize),
            slider(
                "replicas",
                "Replicas (time-slicing, MPS)",
                (1.0, 8.0, 1.0),
                self.replicas as f64,
                format!("{} replicas", self.replicas),
            ),
            pick("layout", "MIG layout", &names, self.layout),
            pick("fault", "Trial 1", &FAULTS, self.fault as usize),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("mode") {
            self.mode = [Mode::Whole, Mode::Slicing, Mode::Mps, Mode::Mig][i.min(3)];
        }
        if let Some(v) = action.set("replicas") {
            self.replicas = stop(v, 1, 8) as usize;
        }
        if let Some(i) = action.picked("layout") {
            self.layout = i.min(LAYOUTS.len() - 1);
        }
        if let Some(i) = action.picked("fault") {
            self.fault = [Fault::None, Fault::Leak, Fault::Crash][i.min(2)];
        }
    }

    fn readout(&self) -> String {
        let pods = self.pods();
        let parts: Vec<String> = pods
            .iter()
            .enumerate()
            .map(|(i, o)| format!("{} {}", PODS[i].name, fate_text(&o.fate)))
            .collect();
        format!(
            "Offered as {}, with trial-1 that {}, the node advertises {}, and {} of 5 pods run: {}.",
            self.how(),
            FAULTS_SAID[self.fault as usize],
            self.advertised(),
            self.running(),
            parts.join("; ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "running" => is(want, self.running()),
            "harmless" => flag(want, self.harmless()),
            "harmed" => is(want, self.harmed()),
            _ => false,
        })
    }
}

// The MIG grid.

/// An A100 40 GB to partition by hand.
#[derive(Clone, Debug)]
pub struct Mig {
    profile: usize,
    layout: Vec<Instance>,
    said: String,
}

impl Mig {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            profile: 1,
            layout: Vec::new(),
            said: "Pick a profile, then press a slice to start an instance there.".to_owned(),
        }
    }

    fn fits(&self) -> usize {
        holding(&self.layout, TRIAL_GIB)
    }

    fn press(&mut self, slice: usize) {
        if let Some(k) = self.layout.iter().position(|&(p, s)| {
            let e = s + PROFILES[p].slices;
            (s..e).contains(&slice)
        }) {
            let (p, s) = self.layout.remove(k);
            self.said = format!("Removed {} at slice {s}.", PROFILES[p].name);
            return;
        }
        match refusal(&self.layout, self.profile, slice) {
            Some(why) => self.said = format!("Refused: {why}"),
            None => {
                self.layout.push((self.profile, slice));
                self.layout.sort_by_key(|&(_, s)| s);
                self.said = format!("Placed {} at slice {slice}.", PROFILES[self.profile].name);
            }
        }
    }

    fn describe(&self) -> String {
        if self.layout.is_empty() {
            return "no instances".to_owned();
        }
        let parts: Vec<String> = self
            .layout
            .iter()
            .map(|&(p, s)| format!("{} at {s}", PROFILES[p].name))
            .collect();
        parts.join(", ")
    }
}

impl Figure for Mig {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p = PROFILES[self.profile];
        svg.text(
            (4.0, 12.0),
            "lf-small lf-bold",
            "A100 40 GB: 8 memory slices",
        );
        let starts: Vec<String> = p.starts.iter().map(ToString::to_string).collect();
        svg.text(
            (396.0, 12.0),
            "lf-end lf-small lf-muted",
            &format!("{} starts at {}", p.name, starts.join(", ")),
        );
        let (x0, per) = (4.0, 49.0);
        for k in 0..MEMORY_SLICES {
            let x = x0 + per * k as f64;
            svg.text(
                (x + per / 2.0, 30.0),
                "lf-mid lf-tiny lf-muted",
                &format!("slice {k}"),
            );
            let allowed = p.starts.contains(&k);
            svg.hit(
                &format!("slice:{k}"),
                &format!("Slice {k}: place {} here or remove what is there", p.name),
                |s| {
                    s.rect(
                        (x + 2.0, 36.0, per - 4.0, 70.0),
                        3.0,
                        if allowed { "lf-bit" } else { "lf-soft" },
                    );
                },
            );
        }
        for &(q, s) in &self.layout {
            let pr = PROFILES[q];
            let x = x0 + per * s as f64 + 4.0;
            let ww = per * pr.slices as f64 - 8.0;
            let class = if pr.gib >= TRIAL_GIB {
                "lf-c1"
            } else {
                "lf-c3"
            };
            svg.hit(
                &format!("slice:{s}"),
                &format!("{} at slice {s}: press to remove", pr.name),
                |g| {
                    g.rect((x, 40.0, ww, 62.0), 3.0, class);
                },
            );
            let label = if pr.slices == 1 {
                pr.name.split('.').next().unwrap_or("").to_owned()
            } else {
                pr.name.to_owned()
            };
            svg.text((x + ww / 2.0, 64.0), "lf-mid lf-tiny lf-bold", &label);
            svg.text(
                (x + ww / 2.0, 80.0),
                "lf-mid lf-tiny",
                &format!("{} GiB", gib(pr.gib)),
            );
            svg.text(
                (x + ww / 2.0, 94.0),
                "lf-mid lf-tiny",
                if pr.gib >= TRIAL_GIB {
                    "holds one"
                } else {
                    "too small"
                },
            );
        }
        let used = compute_used(&self.layout);
        svg.text(
            (4.0, 128.0),
            "lf-small",
            &format!("Compute slices used: {used} of {COMPUTE_SLICES}"),
        );
        for k in 0..COMPUTE_SLICES {
            let x = 4.0 + 56.0 * k as f64;
            svg.rect(
                (x + 2.0, 136.0, 52.0, 16.0),
                3.0,
                if k < used { "lf-on" } else { "lf-box" },
            );
        }
        let fits = self.fits();
        let need = if fits == 0 {
            "no GPU of this layout can take a trial".to_owned()
        } else {
            format!(
                "24 trials need {} GPUs of this layout",
                24_usize.div_ceil(fits)
            )
        };
        svg.text(
            (4.0, 176.0),
            "lf-small lf-bold",
            &format!(
                "{} that hold a 9 GiB trial",
                crate::kit::counted(fits, "instance", "instances")
            ),
        );
        svg.text((4.0, 192.0), "lf-small", &need);
        for (k, line) in wrap(&self.said, 64).iter().take(3).enumerate() {
            svg.text((4.0, 222.0 + 14.0 * k as f64), "lf-small lf-muted", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = PROFILES.iter().map(|p| p.name).collect();
        vec![
            pick("profile", "Profile", &names, self.profile),
            button("clear", "Clear the GPU", !self.layout.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("profile") {
            self.profile = i.min(PROFILES.len() - 1);
        }
        if action.pressed() == Some("clear") {
            self.layout.clear();
            self.said = "Cleared.".to_owned();
        }
        if let Some(k) = action.hit("slice:").and_then(|k| k.parse::<usize>().ok())
            && k < MEMORY_SLICES
        {
            self.press(k);
        }
    }

    fn readout(&self) -> String {
        let fits = self.fits();
        format!(
            "The GPU holds {}; {} of them can take a 9 GiB trial, {}, and {} of {} compute slices are used.",
            self.describe(),
            fits,
            if fits == 0 {
                "so no trial runs here".to_owned()
            } else {
                format!("so 24 trials need {} GPUs", 24_usize.div_ceil(fits))
            },
            compute_used(&self.layout),
            COMPUTE_SLICES
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "fits" => is(want, self.fits()),
            "instances" => is(want, self.layout.len()),
            _ => false,
        })
    }
}

// DRA on three nodes.

#[derive(Clone, Copy, Debug)]
struct DraNode {
    name: &'static str,
    product: &'static str,
    short: &'static str,
    arch: &'static str,
    /// Memory in tenths of a GiB (the model's).
    mem_tenths: u32,
    /// Devices already allocated to other claims, by index.
    taken: &'static [usize],
}

const DRA_NODES: [DraNode; 3] = [
    DraNode {
        name: "node-a",
        product: "NVIDIA A100-SXM4-40GB",
        short: "A100 40 GB",
        arch: "Ampere",
        mem_tenths: 395,
        taken: &[0],
    },
    DraNode {
        name: "node-b",
        product: "NVIDIA H100 80GB HBM3",
        short: "H100",
        arch: "Hopper",
        mem_tenths: 796,
        taken: &[0, 1],
    },
    DraNode {
        name: "node-c",
        product: "NVIDIA L40S",
        short: "L40S",
        arch: "Ada Lovelace",
        mem_tenths: 449,
        taken: &[],
    },
];

const DEVICES_PER_NODE: usize = 4;
const MEMORY_PICKS: [&str; 4] = ["any", "at least 32Gi", "at least 44Gi", "at least 79Gi"];
const MEMORY_GI: [u32; 4] = [0, 32, 44, 79];
const ARCH_PICKS: [&str; 4] = ["any", "Ampere", "Hopper", "Ada Lovelace"];
const COUNT_PICKS: [&str; 3] = ["1", "2", "4"];
const COUNTS: [usize; 3] = [1, 2, 4];

/// A ResourceClaim's selectors against three nodes' ResourceSlices.
#[derive(Clone, Debug)]
pub struct Dra {
    memory: usize,
    arch: usize,
    count: usize,
    ext: bool,
}

impl Dra {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            memory: 0,
            arch: 0,
            count: 0,
            ext: false,
        }
    }

    /// Whether device `d` of `node` passes the class and the claim.
    fn matches(&self, node: &DraNode) -> bool {
        if self.ext {
            // An extended-resource request: the class's selectors only.
            return true;
        }
        node.mem_tenths >= MEMORY_GI[self.memory] * 10
            && (self.arch == 0 || node.arch == ARCH_PICKS[self.arch])
    }

    /// The free matching devices of node `n`, in name order.
    fn free(&self, n: usize) -> Vec<usize> {
        let node = &DRA_NODES[n];
        if !self.matches(node) {
            return Vec::new();
        }
        (0..DEVICES_PER_NODE)
            .filter(|d| !node.taken.contains(d))
            .collect()
    }

    /// The devices first-fit would allocate on node `n`, if it can.
    fn allocation(&self, n: usize) -> Option<Vec<usize>> {
        let free = self.free(n);
        let want = COUNTS[self.count];
        (free.len() >= want).then(|| free[..want].to_vec())
    }

    fn feasible(&self) -> Vec<usize> {
        (0..DRA_NODES.len())
            .filter(|n| self.allocation(*n).is_some())
            .collect()
    }

    fn selector_text(&self) -> String {
        if self.ext {
            return format!("limits: nvidia.com/gpu: {}", COUNTS[self.count]);
        }
        let mut parts = Vec::new();
        if self.memory > 0 {
            parts.push(format!("memory >= {}Gi", MEMORY_GI[self.memory]));
        }
        if self.arch > 0 {
            parts.push(format!("architecture == \"{}\"", ARCH_PICKS[self.arch]));
        }
        let sel = if parts.is_empty() {
            "no selector".to_owned()
        } else {
            parts.join(" && ")
        };
        format!("count {}, {sel}", COUNTS[self.count])
    }
}

impl Figure for Dra {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (4.0, 12.0),
            "lf-small lf-bold",
            if self.ext {
                "Pod, extended resource:"
            } else {
                "ResourceClaim, class gpu.nvidia.com:"
            },
        );
        for (k, line) in wrap(&self.selector_text(), 56).iter().take(2).enumerate() {
            svg.text((4.0, 28.0 + 12.0 * k as f64), "lf-small lf-mono", line);
        }
        for (n, node) in DRA_NODES.iter().enumerate() {
            let x = 4.0 + 132.0 * n as f64;
            let alloc = self.allocation(n);
            svg.rect(
                (x, 48.0, 128.0, 208.0),
                4.0,
                if alloc.is_some() {
                    "lf-box lf-chosen"
                } else {
                    "lf-box"
                },
            );
            svg.text((x + 6.0, 64.0), "lf-small lf-bold", node.name);
            svg.text((x + 6.0, 77.0), "lf-tiny", node.short);
            svg.text(
                (x + 6.0, 89.0),
                "lf-tiny lf-muted",
                &format!(
                    "{}, {}.{}Gi",
                    node.arch,
                    node.mem_tenths / 10,
                    node.mem_tenths % 10
                ),
            );
            let matched = self.matches(node);
            for d in 0..DEVICES_PER_NODE {
                let y = 96.0 + 30.0 * d as f64;
                let taken = node.taken.contains(&d);
                let mine = alloc.as_ref().is_some_and(|a| a.contains(&d));
                let (class, word) = if taken {
                    ("lf-soft", "allocated")
                } else if mine {
                    ("lf-c1", "given")
                } else if matched {
                    ("lf-box", "match, free")
                } else {
                    ("lf-box", "no match")
                };
                svg.rect((x + 6.0, y, 116.0, 26.0), 3.0, class);
                svg.text((x + 12.0, y + 17.0), "lf-tiny lf-bold", &format!("gpu-{d}"));
                svg.text((x + 46.0, y + 17.0), "lf-tiny", word);
            }
            svg.text(
                (x + 64.0, 247.0),
                "lf-mid lf-small lf-bold",
                if alloc.is_some() {
                    "can take it"
                } else {
                    "cannot"
                },
            );
        }
        let f = self.feasible();
        let names: Vec<&str> = f.iter().map(|n| DRA_NODES[*n].name).collect();
        let line = if names.is_empty() {
            "No node can take the pod: it stays pending.".to_owned()
        } else {
            format!(
                "{} can take the pod: {}.",
                crate::kit::counted(names.len(), "node", "nodes"),
                names.join(", ")
            )
        };
        for (k, l) in wrap(&line, 64).iter().take(2).enumerate() {
            svg.text((4.0, 278.0 + 14.0 * k as f64), "lf-small", l);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("memory", "Memory", &MEMORY_PICKS, self.memory),
            pick("arch", "Architecture", &ARCH_PICKS, self.arch),
            pick("count", "Count", &COUNT_PICKS, self.count),
            toggle("ext", "As an extended resource", self.ext),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("memory") {
            self.memory = i.min(MEMORY_PICKS.len() - 1);
        }
        if let Some(i) = action.picked("arch") {
            self.arch = i.min(ARCH_PICKS.len() - 1);
        }
        if let Some(i) = action.picked("count") {
            self.count = i.min(COUNTS.len() - 1);
        }
        if action.pressed() == Some("ext") {
            self.ext = !self.ext;
        }
    }

    fn readout(&self) -> String {
        let parts: Vec<String> = (0..DRA_NODES.len())
            .map(|n| {
                let node = &DRA_NODES[n];
                match self.allocation(n) {
                    Some(a) => {
                        let names: Vec<String> = a.iter().map(|d| format!("gpu-{d}")).collect();
                        format!(
                            "{} ({}) would give {}",
                            node.name,
                            node.product,
                            names.join(" and ")
                        )
                    }
                    None => format!(
                        "{} ({}) has {} free matching",
                        node.name,
                        node.product,
                        self.free(n).len()
                    ),
                }
            })
            .collect();
        format!(
            "{} ({}): {} of 3 nodes can take the pod; {}.",
            if self.ext {
                "As an extended resource"
            } else {
                "As a claim"
            },
            self.selector_text(),
            self.feasible().len(),
            parts.join("; ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "feasible" => is(want, self.feasible().len()),
            "ext" => flag(want, self.ext),
            _ => false,
        })
    }
}

// Scoring GPU nodes.

/// A node's allocatable: millicores, MiB, GPUs.
const NODE_ALLOC: [i64; 3] = [64_000, 512 * 1024, 4];
/// A sweep trial's requests.
const TRIAL: [i64; 3] = [8_000, 64 * 1024, 1];
/// The fine-tune's requests.
const FINETUNE: [i64; 3] = [32_000, 256 * 1024, 4];
const PACK_NODES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Strategy {
    /// The default: `LeastAllocated` over cpu and memory, weight 1 each.
    Least,
    /// `MostAllocated` over cpu 1, memory 1 and `nvidia.com/gpu` 3.
    MostGpu,
}

const STRATEGY_NAMES: [&str; 2] = ["LeastAllocated (default)", "MostAllocated, GPU weight 3"];

/// `leastRequestedScore` of `least_allocated.go`.
fn least_requested(requested: i64, capacity: i64) -> i64 {
    if capacity == 0 || requested > capacity {
        return 0;
    }
    (capacity - requested) * 100 / capacity
}

/// `mostRequestedScore` of `most_allocated.go`.
fn most_requested(requested: i64, capacity: i64) -> i64 {
    if capacity == 0 {
        return 0;
    }
    requested.min(capacity) * 100 / capacity
}

/// NodeResourcesFit's score for `pod` on a node with `allocated` already.
/// The resources are the strategy's list; the GPU is in it only under
/// `MostGpu`, and `resource_allocation.go` skips it when the pod asks
/// for none.
fn fit_score(strategy: Strategy, allocated: [i64; 3], pod: [i64; 3]) -> i64 {
    let weights: [i64; 3] = match strategy {
        Strategy::Least => [1, 1, 0],
        Strategy::MostGpu => [1, 1, 3],
    };
    let (mut score, mut sum) = (0, 0);
    for (r, &weight) in weights.iter().enumerate() {
        if weight == 0 || (r == 2 && pod[2] == 0) {
            continue;
        }
        let requested = allocated[r] + pod[r];
        let s = match strategy {
            Strategy::Least => least_requested(requested, NODE_ALLOC[r]),
            Strategy::MostGpu => most_requested(requested, NODE_ALLOC[r]),
        };
        score += s * weight;
        sum += weight;
    }
    if sum == 0 { 0 } else { score / sum }
}

/// `balancedResourceScore` over cpu and memory.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn balance_part(requested: [i64; 2]) -> i64 {
    let f = |r: usize| (requested[r] as f64 / NODE_ALLOC[r] as f64).min(1.0);
    let std = ((f(0) - f(1)) / 2.0).abs();
    ((1.0 - std) * 100.0) as i64
}

/// `balancedResourceScorer`: the change in balance the pod makes.
fn balanced(allocated: [i64; 3], pod: [i64; 3]) -> i64 {
    let with = balance_part([allocated[0] + pod[0], allocated[1] + pod[1]]);
    let without = balance_part([allocated[0], allocated[1]]);
    50 + (50 + with - without) / 2
}

/// (fit, balance, total) for `pod` on a node with `allocated`.
fn node_score(strategy: Strategy, allocated: [i64; 3], pod: [i64; 3]) -> (i64, i64, i64) {
    let fit = fit_score(strategy, allocated, pod);
    let bal = balanced(allocated, pod);
    (fit, bal, fit + bal)
}

fn fits(allocated: [i64; 3], pod: [i64; 3]) -> bool {
    (0..3).all(|r| allocated[r] + pod[r] <= NODE_ALLOC[r])
}

/// Four GPU nodes, trials and a fine-tune.
#[derive(Clone, Debug)]
pub struct Pack {
    strategy: Strategy,
    allocated: [[i64; 3]; PACK_NODES],
    trials: usize,
    finetune: Option<usize>,
    said: String,
}

impl Pack {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self::with(Strategy::Least)
    }

    fn with(strategy: Strategy) -> Self {
        Self {
            strategy,
            allocated: [[0; 3]; PACK_NODES],
            trials: 0,
            finetune: None,
            said: "Press Schedule a trial.".to_owned(),
        }
    }

    /// Where `pod` would go: the feasible node with the highest total,
    /// the first on a tie.
    fn choose(&self, pod: [i64; 3]) -> Option<usize> {
        let mut best: Option<(usize, i64)> = None;
        for (n, &a) in self.allocated.iter().enumerate() {
            if !fits(a, pod) {
                continue;
            }
            let total = node_score(self.strategy, a, pod).2;
            if best.is_none_or(|(_, b)| total > b) {
                best = Some((n, total));
            }
        }
        best.map(|(n, _)| n)
    }

    fn message(&self, pod: [i64; 3]) -> String {
        // Every node fails here for the same reason in this model.
        let short: Vec<&str> = ["cpu", "memory", "nvidia.com/gpu"]
            .iter()
            .enumerate()
            .filter(|(r, _)| {
                self.allocated
                    .iter()
                    .any(|a| a[*r] + pod[*r] > NODE_ALLOC[*r])
            })
            .map(|(_, n)| *n)
            .collect();
        let mut counts: Vec<String> = short
            .iter()
            .map(|name| {
                let r = ["cpu", "memory", "nvidia.com/gpu"]
                    .iter()
                    .position(|x| x == name)
                    .unwrap_or(0);
                let n = self
                    .allocated
                    .iter()
                    .filter(|a| a[r] + pod[r] > NODE_ALLOC[r])
                    .count();
                format!("{n} Insufficient {name}")
            })
            .collect();
        counts.sort();
        format!("0/4 nodes are available: {}.", counts.join(", "))
    }

    fn place_trial(&mut self) {
        match self.choose(TRIAL) {
            Some(n) => {
                for (a, t) in self.allocated[n].iter_mut().zip(TRIAL) {
                    *a += t;
                }
                self.trials += 1;
                self.said = format!("Trial {} is bound to gpu-{}.", self.trials, n + 1);
            }
            None => self.said = format!("The trial stays pending: {}", self.message(TRIAL)),
        }
    }

    fn place_finetune(&mut self) {
        if self.finetune.is_some() {
            return;
        }
        match self.choose(FINETUNE) {
            Some(n) => {
                for (a, t) in self.allocated[n].iter_mut().zip(FINETUNE) {
                    *a += t;
                }
                self.finetune = Some(n);
                self.said = format!("The fine-tune is bound to gpu-{}.", n + 1);
            }
            None => {
                self.said = format!("The fine-tune stays pending: {}", self.message(FINETUNE));
            }
        }
    }

    /// No node has 4 free GPUs, and the fine-tune is not running.
    fn blocked(&self) -> bool {
        self.finetune.is_none() && self.allocated.iter().all(|a| a[2] > 0)
    }

    fn whole_free(&self) -> usize {
        self.allocated.iter().filter(|a| a[2] == 0).count()
    }
}

/// Trials scheduled from empty until the fine-tune can no longer start.
fn trials_until_blocked(strategy: Strategy) -> u32 {
    let mut p = Pack::with(strategy);
    let mut n = 0;
    while !p.blocked() && n < 16 {
        p.place_trial();
        n += 1;
    }
    n
}

impl Figure for Pack {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (4.0, 12.0),
            "lf-small lf-bold",
            &format!("Scoring: {}", STRATEGY_NAMES[self.strategy as usize]),
        );
        svg.text(
            (396.0, 12.0),
            "lf-end lf-small lf-muted",
            &format!(
                "{} placed",
                crate::kit::counted(self.trials, "trial", "trials")
            ),
        );
        let next = self.choose(TRIAL);
        for (n, &a) in self.allocated.iter().enumerate() {
            let x = 4.0 + 99.0 * n as f64;
            svg.rect(
                (x, 22.0, 94.0, 196.0),
                4.0,
                if next == Some(n) {
                    "lf-box lf-chosen"
                } else {
                    "lf-box"
                },
            );
            svg.text(
                (x + 47.0, 38.0),
                "lf-mid lf-small lf-bold",
                &format!("gpu-{}", n + 1),
            );
            let ft = self.finetune == Some(n);
            for g in 0..4 {
                let y = 46.0 + 26.0 * g as f64;
                let used = (g as i64) < a[2];
                let (class, word) = if !used {
                    ("lf-box", "free")
                } else if ft {
                    ("lf-c2", "fine-tune")
                } else {
                    ("lf-c1", "trial")
                };
                svg.rect((x + 8.0, y, 78.0, 22.0), 3.0, class);
                svg.text((x + 47.0, y + 15.0), "lf-mid lf-tiny", word);
            }
            svg.text(
                (x + 47.0, 166.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{} of 64 CPUs", a[0] / 1000),
            );
            svg.text(
                (x + 47.0, 178.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{} of 512 GiB", a[1] / 1024),
            );
            let line = if fits(a, TRIAL) {
                let (fit, bal, total) = node_score(self.strategy, a, TRIAL);
                format!("{fit} + {bal} = {total}")
            } else {
                "full".to_owned()
            };
            svg.text((x + 47.0, 196.0), "lf-mid lf-tiny lf-muted", "next trial:");
            svg.text((x + 47.0, 209.0), "lf-mid lf-tiny", &line);
        }
        let whole = self.whole_free();
        svg.text(
            (4.0, 238.0),
            "lf-small lf-bold",
            &if self.finetune.is_some() {
                "The fine-tune runs.".to_owned()
            } else if whole == 0 {
                "No node has 4 free GPUs: the fine-tune cannot start.".to_owned()
            } else {
                format!(
                    "{} with 4 free GPUs: the fine-tune could start.",
                    crate::kit::counted(whole, "node", "nodes")
                )
            },
        );
        for (k, line) in wrap(&self.said, 64).iter().take(3).enumerate() {
            svg.text((4.0, 258.0 + 14.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "strategy",
                "Scoring",
                &STRATEGY_NAMES,
                self.strategy as usize,
            ),
            button("trial", "Schedule a trial", self.trials < 16),
            button(
                "finetune",
                "Schedule the fine-tune",
                self.finetune.is_none(),
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("strategy") {
            *self = Self::with(if i == 1 {
                Strategy::MostGpu
            } else {
                Strategy::Least
            });
        }
        match action.pressed() {
            Some("trial") => self.place_trial(),
            Some("finetune") => self.place_finetune(),
            Some("reset") => *self = Self::with(self.strategy),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let gpus: Vec<String> = self
            .allocated
            .iter()
            .enumerate()
            .map(|(n, a)| format!("gpu-{} {} free", n + 1, NODE_ALLOC[2] - a[2]))
            .collect();
        format!(
            "Under {}, {} placed ({}); {}.",
            STRATEGY_NAMES[self.strategy as usize],
            crate::kit::counted(self.trials, "trial is", "trials are"),
            gpus.join(", "),
            if self.finetune.is_some() {
                "the fine-tune runs".to_owned()
            } else if self.whole_free() == 0 {
                "no node has 4 free GPUs, so the fine-tune cannot start".to_owned()
            } else {
                format!(
                    "{} 4 free GPUs, so the fine-tune could start",
                    crate::kit::counted(self.whole_free(), "node has", "nodes have")
                )
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "blocked" => flag(want, self.blocked()),
            "trials" => is(want, self.trials),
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
        // Time-slicing: 8 GPUs × 4 replicas.
        assert_eq!(8 * 4, 32);
        // MPS with 5 replicas: 8 GiB a client, under a trial's 9.
        assert!((GPU_GIB / 5.0 - 8.0).abs() < 1e-9);
        let five: f64 = PODS.iter().map(|p| p.uses).sum();
        assert!((five - 39.0).abs() < 1e-9);
        // The speed model.
        assert!((trial_hours(1.0) - 1.0).abs() < 1e-9);
        assert!((trial_hours(0.25) - 1.6).abs() < 1e-9);
        assert!((trial_hours(1.0 / 7.0) - 2.8).abs() < 1e-9);
        assert!((sweep_gpu_hours(4, 0.25) - 9.6).abs() < 1e-9);
        assert!((sweep_gpu_hours(1, 1.0) - 24.0).abs() < 1e-9);
        assert!((sweep_gpu_hours(4, 1.0 / 7.0) - 16.8).abs() < 1e-9);
        // MIG: at most 4 instances hold 9 GiB, so 6 GPUs.
        assert_eq!(best_fits(), 4);
        assert_eq!(24_usize.div_ceil(best_fits()), 6);
        // Packing.
        assert_eq!(trials_until_blocked(Strategy::Least), 4);
        assert_eq!(trials_until_blocked(Strategy::MostGpu), 13);
        assert_eq!(node_score(Strategy::Least, [0, 0, 0], TRIAL), (87, 75, 162));
        assert_eq!(node_score(Strategy::Least, TRIAL, TRIAL), (75, 75, 150));
        assert_eq!(
            node_score(Strategy::MostGpu, [0, 0, 0], TRIAL),
            (19, 75, 94)
        );
        assert_eq!(node_score(Strategy::MostGpu, TRIAL, TRIAL), (40, 75, 115));
        assert_eq!(gib(9.62), "9.62");
        assert_eq!(gib(19.5), "19.5");
        assert_eq!(gib(40.0), "40");
        assert_eq!(wrap("a bb ccc dd", 6), vec!["a bb", "ccc dd"]);
    }

    #[test]
    fn the_lesson_holds_its_shape() {
        let lesson = gpus();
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
                assert!(
                    body.ends_with(
                        "Next: queues and quotas on Kubernetes, with Kueue and Volcano."
                    )
                );
            }
            _ => panic!("the lesson must end with text"),
        }
        // No GPU UUID leaks into the text.
        for step in &lesson.steps {
            if let learn_types::Step::Text { body } = step {
                assert!(!body.contains("UUID: GPU-"));
            }
        }
    }

    // MIG.

    #[test]
    fn every_legal_layout_keeps_to_seven_compute_slices() {
        let all = all_layouts();
        assert!(all.len() > 10);
        for l in &all {
            assert!(compute_used(l) <= COMPUTE_SLICES, "{l:?}");
            let slices: usize = l.iter().map(|(p, _)| PROFILES[*p].slices).sum();
            assert!(slices <= MEMORY_SLICES);
        }
        // The layouts that reach 4 holding a trial: four 1g.10gb, or three
        // 2g.10gb and a 1g.10gb.
        let best: Vec<&Vec<Instance>> = all.iter().filter(|l| holding(l, TRIAL_GIB) == 4).collect();
        assert!(best.iter().all(|l| l.len() == 4));
        assert_eq!(best.len(), 8);
        // Each: 2-slice instances at 0, 2, 4 and 6, the last a 1g.10gb.
        for l in &best {
            assert_eq!(l.iter().map(|(_, s)| *s).collect::<Vec<_>>(), [0, 2, 4, 6]);
            assert!(l.iter().all(|(p, _)| *p == 1 || *p == 2));
            assert_eq!(l[3].0, 1);
        }
        // The figure offers two of them.
        let offered = LAYOUTS
            .iter()
            .filter(|(_, l)| holding(l, TRIAL_GIB) == 4)
            .count();
        assert_eq!(offered, 2);
        assert!(
            best.iter()
                .any(|l| l.as_slice() == [(1, 0), (1, 2), (1, 4), (1, 6)])
        );
        assert!(
            best.iter()
                .any(|l| l.as_slice() == [(2, 0), (2, 2), (2, 4), (1, 6)])
        );
        assert_eq!(compute_used(&[(2, 0), (2, 2), (2, 4), (1, 6)]), 7);
        assert_eq!(compute_used(&[(1, 0), (1, 2), (1, 4), (1, 6)]), 4);
        // Seven 1g.5gb hold none.
        assert_eq!(holding(LAYOUTS[0].1, TRIAL_GIB), 0);
        // At most three 2g.10gb.
        assert!(
            all.iter()
                .all(|l| l.iter().filter(|(p, _)| *p == 2).count() <= 3)
        );
        // The figure's offered layouts are all legal.
        for (name, layout) in LAYOUTS {
            let mut built: Vec<Instance> = Vec::new();
            for &(p, s) in layout {
                assert!(refusal(&built, p, s).is_none(), "{name}");
                built.push((p, s));
            }
        }
    }

    #[test]
    fn the_grid_refuses_and_reaches_its_goal() {
        let mut f = Mig::new(&fig("kgpu-mig"));
        assert!(!f.reached("fits=4"));
        // 2g.10gb at slice 1 is refused; at 6 too.
        f.act(&choose("profile", 2));
        f.act(&hit("slice:1"));
        assert!(f.layout.is_empty() && f.said.starts_with("Refused"));
        f.act(&hit("slice:6"));
        assert!(f.layout.is_empty());
        for s in ["slice:0", "slice:2", "slice:4"] {
            f.act(&hit(s));
        }
        assert_eq!(f.layout.len(), 3);
        f.act(&choose("profile", 1));
        f.act(&hit("slice:6"));
        assert!(f.reached("fits=4&instances=4"));
        assert!(f.readout().contains("24 trials need 6 GPUs"));
        // Pressing an instance removes it.
        f.act(&hit("slice:3"));
        assert_eq!(f.layout.len(), 3);
        f.act(&press("clear"));
        assert!(f.layout.is_empty());
        // Seven 1g.5gb: seven instances, none holds a trial.
        f.act(&choose("profile", 0));
        for s in 0..8 {
            f.act(&hit(&format!("slice:{s}")));
        }
        assert!(f.reached("instances=7&fits=0"));
    }

    // Sharing one GPU.

    fn share(mode: usize, replicas: usize, layout: usize, fault: usize) -> Share {
        let mut f = Share::new(&fig("kgpu-share"));
        f.act(&choose("mode", mode));
        f.act(&set("replicas", replicas as f64));
        f.act(&choose("layout", layout));
        f.act(&choose("fault", fault));
        f
    }

    #[test]
    fn only_time_slicing_runs_five() {
        let start = Share::new(&fig("kgpu-share"));
        assert!(!start.reached("running=5") && !start.reached("harmless=1"));
        assert_eq!(start.running(), 1);
        for mode in 0..4 {
            for replicas in 1..=8 {
                for layout in 0..LAYOUTS.len() {
                    for fault in 0..3 {
                        let f = share(mode, replicas, layout, fault);
                        let five = f.reached("running=5");
                        assert_eq!(five, mode == 1 && replicas >= 5 && fault == 0);
                        let harmless = f.reached("harmless=1");
                        assert_eq!(
                            harmless,
                            mode == 3 && (layout == 1 || layout == 2) && fault == 2,
                            "{mode} {replicas} {layout} {fault}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn what_each_way_isolates() {
        // MPS, 5 replicas: limit 8 GiB, the trials fail, the notebook runs.
        let f = share(2, 5, 1, 0);
        assert_eq!(f.running(), 1);
        assert_eq!(f.pods()[0].fate, Fate::Failed("over its MPS limit"));
        // MPS, 4 replicas: 10 GiB each, four trials run, the notebook waits.
        let f = share(2, 4, 1, 0);
        assert_eq!(f.running(), 4);
        // A fault under MPS or time-slicing harms every other running pod.
        assert_eq!(share(2, 4, 1, 2).harmed(), 3);
        assert_eq!(share(1, 5, 1, 2).harmed(), 4);
        // A leak under time-slicing takes everyone's memory.
        assert_eq!(share(1, 5, 1, 1).harmed(), 4);
        // A leak under MPS or MIG stays at trial-1's limit.
        assert_eq!(share(2, 4, 1, 1).harmed(), 0);
        assert_eq!(share(3, 1, 1, 1).harmed(), 0);
        // Under MIG, three 2g.10gb and a 1g.5gb run three trials and the notebook.
        let f = share(3, 1, 3, 0);
        assert_eq!(f.running(), 4);
        assert!(matches!(f.pods()[3].fate, Fate::Pending(_)));
        // Seven 1g.5gb: only the notebook fits.
        assert_eq!(share(3, 1, 0, 0).running(), 1);
        // Whole GPU: one pod, nothing harmed.
        assert_eq!(share(0, 8, 0, 2).harmed(), 0);
        assert_eq!(share(3, 1, 1, 0).advertised(), "nvidia.com/mig-1g.10gb: 4");
        assert_eq!(
            share(3, 1, 2, 0).advertised(),
            "nvidia.com/mig-2g.10gb: 3, nvidia.com/mig-1g.10gb: 1"
        );
        assert!(share(1, 6, 0, 0).readout().ends_with('.'));
    }

    // DRA.

    #[test]
    fn the_claims_that_one_node_meets() {
        let start = Dra::new(&fig("kgpu-dra"));
        assert_eq!(start.feasible(), vec![0, 1, 2]);
        assert!(!start.reached("feasible=1&ext=0"));
        let mut ones = Vec::new();
        for m in 0..4 {
            for a in 0..4 {
                for c in 0..3 {
                    let mut f = Dra::new(&fig("kgpu-dra"));
                    f.act(&choose("memory", m));
                    f.act(&choose("arch", a));
                    f.act(&choose("count", c));
                    if f.reached("feasible=1&ext=0") {
                        ones.push((m, a, c));
                    }
                }
            }
        }
        // Memory of 80Gi, alone.
        assert!(ones.contains(&(3, 0, 0)));
        // Hopper, alone.
        assert!(ones.contains(&(0, 2, 0)));
        // A count of 4, alone: only node-c.
        assert!(ones.contains(&(0, 0, 2)));
        let mut f = Dra::new(&fig("kgpu-dra"));
        f.act(&choose("memory", 3));
        assert_eq!(f.allocation(1), Some(vec![2]));
        f.act(&choose("count", 1));
        assert_eq!(f.allocation(1), Some(vec![2, 3]));
        assert!(
            f.readout()
                .contains("node-b (NVIDIA H100 80GB HBM3) would give gpu-2 and gpu-3")
        );
        // As an extended resource the selectors drop away.
        f.act(&press("ext"));
        assert_eq!(f.feasible().len(), 3);
        f.act(&choose("count", 2));
        assert_eq!(f.feasible(), vec![2]);
        assert!(f.reached("feasible=1&ext=1") && !f.reached("feasible=1&ext=0"));
        // Twelve GPUs, three of them taken.
        let taken: usize = DRA_NODES.iter().map(|n| n.taken.len()).sum();
        assert_eq!((3 * DEVICES_PER_NODE, taken), (12, 3));
    }

    // Packing.

    #[test]
    fn spreading_blocks_the_fine_tune_after_four() {
        let mut f = Pack::new(&fig("kgpu-pack"));
        assert!(!f.reached("blocked=1&trials=4"));
        for _ in 0..4 {
            f.act(&press("trial"));
        }
        assert_eq!(f.allocated.map(|a| a[2]), [1, 1, 1, 1]);
        assert!(f.reached("blocked=1&trials=4"));
        f.act(&press("finetune"));
        assert_eq!(f.finetune, None);
        assert!(
            f.said
                .contains("0/4 nodes are available: 4 Insufficient nvidia.com/gpu.")
        );
        // Packing: 12 trials leave gpu-4 whole, and the fine-tune starts there.
        let mut g = Pack::new(&fig("kgpu-pack"));
        g.act(&choose("strategy", 1));
        for _ in 0..12 {
            g.act(&press("trial"));
        }
        assert_eq!(g.allocated.map(|a| a[2]), [4, 4, 4, 0]);
        assert!(!g.blocked());
        g.act(&press("finetune"));
        assert_eq!(g.finetune, Some(3));
        assert!(g.readout().contains("the fine-tune runs"));
        // A 17th trial on full nodes stays pending.
        let mut h = Pack::new(&fig("kgpu-pack"));
        for _ in 0..16 {
            h.act(&press("trial"));
        }
        h.place_trial();
        assert_eq!(h.trials, 16);
        assert!(h.said.contains("4 Insufficient nvidia.com/gpu"));
    }

    #[test]
    fn the_default_ignores_the_gpu_in_scoring() {
        // Under LeastAllocated, a node's GPUs change nothing in its score.
        assert_eq!(
            fit_score(Strategy::Least, [8_000, 64 * 1024, 0], TRIAL),
            fit_score(Strategy::Least, [8_000, 64 * 1024, 3], TRIAL)
        );
        // Under MostGpu they do.
        assert!(
            fit_score(Strategy::MostGpu, [8_000, 64 * 1024, 3], TRIAL)
                > fit_score(Strategy::MostGpu, [8_000, 64 * 1024, 0], TRIAL)
        );
        // A trial keeps CPU and memory in step, so balance is 75 throughout.
        for k in 0..4 {
            let a = [8_000 * k, 64 * 1024 * k, k];
            assert_eq!(balanced(a, TRIAL), 75);
        }
        assert_eq!(least_requested(10, 5), 0);
        assert_eq!(most_requested(10, 5), 100);
    }

    #[test]
    fn every_figure_draws_with_hits_and_labels() {
        let sh = Share::new(&fig("kgpu-share")).draw();
        assert!(sh.contains("A100 40 GB") && sh.contains("nvidia.com/gpu: 1"));
        assert!(sh.contains("pending: no GPU left"));
        let mg = Mig::new(&fig("kgpu-mig")).draw();
        assert!(mg.contains(r#"data-hit="slice:0""#) && mg.contains(r#"data-hit="slice:7""#));
        assert!(mg.contains("Compute slices used: 0 of 7"));
        let dr = Dra::new(&fig("kgpu-dra")).draw();
        assert!(
            dr.contains("node-b") && dr.contains("allocated") && dr.contains("3 nodes can take")
        );
        let pk = Pack::new(&fig("kgpu-pack")).draw();
        assert!(pk.contains("gpu-4") && pk.contains("87 + 75 = 162"));
        let mut m = share(3, 1, 2, 2);
        m.act(&choose("fault", 2));
        assert!(m.draw().contains("failed: its own fatal fault"));
    }
}
