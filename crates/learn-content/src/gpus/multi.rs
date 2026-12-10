//! Lesson 9: more than one GPU in a machine.
//!
//! Its figures: four devices, two jobs and their `CUDA_VISIBLE_DEVICES`,
//! with the physical device behind each index by the CUDA 13.2 guide's
//! rules; a node of two NUMA nodes and four GPUs drawn from a stated
//! topology matrix, with four processes to place; a plate split over two
//! GPUs, its halo crossing through the host or directly, and the step time
//! as a model; and one GPU shared by three jobs under time slicing, MPS or
//! MIG, with what an out-of-memory or a fault in one does to the others by
//! the documented rules.
//!
//! The course's CUDA release is 13.2. Sources, all read on 10 December
//! 2026: the CUDA Programming Guide v13.2 (2.1.6 Runtime Initialization,
//! 2.4.1 Unified Virtual Address Space, 3.4 Programming Systems with
//! Multiple GPUs: 3.4.1.1 to 3.4.1.3, 3.4.2.1, 3.4.2.2; 4.7 Lazy Loading;
//! 5.2.1.1 `CUDA_VISIBLE_DEVICES`, 5.2.1.2 `CUDA_DEVICE_ORDER`); the CUDA
//! Runtime API v13.2 (6.1 Device Management, 6.10 Memory Management,
//! 6.14 Peer Device Memory Access, 6.37 `cudaError`); NVIDIA's Multi-Process
//! Service documentation and its Multi-Instance GPU User Guide (pages last
//! updated 11 and 4 November 2026); the GPU Operator's page on time-slicing;
//! the nvidia-smi documentation; NVIDIA's NVLink, A100 and H100 pages; the
//! NCCL 2.32.3 documentation; PyTorch 2.15's CUDA semantics and `torch.cuda`
//! pages; Hugging Face Accelerate's Big Model Inference page (its links
//! name v1.16.0); Slurm 25.11.0's archived `sbatch`, `srun`, `gres` and
//! `gres.conf` pages; the `numactl` manual page on man7.org; LUMI's pages
//! on LUMI-G and on distribution and binding, CINECA's page on Leonardo
//! and JSC's JUPITER technical overview (last updated 26 June 2026).
//! SURF's wiki answered 401 and was not read.
//!
//! Run for the lesson on laptopone (RTX 3050 Ti Laptop GPU, driver
//! 595.112.07, CUDA 13.2 Update 2, `nvcc -O2 -arch=sm_86 -std=c++17`):
//! `multi.cu` with `enum` under five values of `CUDA_VISIBLE_DEVICES`,
//! `share.sh` for one block and for 240, `mem.sh`, `ctx.sh`, and
//! `nvidia-smi -L` and `topo -m`. Run on the server: `visible.rs` and
//! `plate.rs`, built with rustc 1.99.1 `-O`. Nothing with two GPUs ran.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![multi()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "mgpu-visible" => Box::new(Visible::new(spec)),
        "mgpu-topo" => Box::new(Topo::new(spec)),
        "mgpu-split" => Box::new(Split::new(spec)),
        "mgpu-share" => Box::new(Share::new(spec)),
        _ => return None,
    })
}

/// `multi.cu`, as run on laptopone.
const MULTI_CU: &str = r###"// multi.cu: one GPU, seen and shared: enumeration, two processes, two threads, the context.
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <thread>
#include <unistd.h>

using Clock = std::chrono::steady_clock;
static double ms_since(Clock::time_point t) {
    return std::chrono::duration<double, std::milli>(Clock::now() - t).count();
}

// Every thread does `iters` dependent multiply-adds: a fixed amount of work.
__global__ void work(long long iters, float *out) {
    float x = threadIdx.x;
    for (long long i = 0; i < iters; i++) x = fmaf(x, 0.999f, 0.001f);
    out[blockIdx.x * blockDim.x + threadIdx.x] = x;
}

static void check(cudaError_t e, const char *what) {
    if (e != cudaSuccess) {
        printf("%s: %s (%s)\n", what, cudaGetErrorName(e), cudaGetErrorString(e));
        exit(1);
    }
}

// reps kernels of `blocks` blocks into `stream`, then wait for them.
static void loop(cudaStream_t stream, int blocks, int reps, long long iters, float *out) {
    for (int r = 0; r < reps; r++) work<<<blocks, 128, 0, stream>>>(iters, out);
    check(cudaStreamSynchronize(stream), "sync");
}

int main(int argc, char **argv) {
    const char *mode = argc > 1 ? argv[1] : "enum";
    if (!strcmp(mode, "enum")) {
        const char *v = getenv("CUDA_VISIBLE_DEVICES");
        printf("CUDA_VISIBLE_DEVICES=%s\n", v ? (*v ? v : "(empty)") : "(not set)");
        int n = -1;
        cudaError_t e = cudaGetDeviceCount(&n);
        printf("cudaGetDeviceCount: %s, count %d\n", cudaGetErrorName(e), n);
        for (int d = 0; d < (e == cudaSuccess ? n : 0); d++) {
            cudaDeviceProp p;
            check(cudaGetDeviceProperties(&p, d), "properties");
            printf("  device %d: %s, PCI bus %d, %d SMs, %.2f GiB\n", d, p.name, p.pciBusID,
                   p.multiProcessorCount, p.totalGlobalMem / 1073741824.0);
        }
        int bad = e == cudaSuccess ? n : 0;
        printf("cudaSetDevice(%d): %s\n", bad, cudaGetErrorName(cudaSetDevice(bad)));
        return 0;
    }
    int blocks = argc > 2 ? atoi(argv[2]) : 1;
    int reps = argc > 3 ? atoi(argv[3]) : 50;
    long long iters = argc > 4 ? atoll(argv[4]) : 2500000LL;
    if (!strcmp(mode, "ctx")) {
        auto t = Clock::now();
        check(cudaSetDevice(0), "set device");
        double t_set = ms_since(t);
        size_t free0, total;
        check(cudaMemGetInfo(&free0, &total), "mem info");
        float *out;
        check(cudaMalloc(&out, 4096 * 128 * sizeof(float)), "malloc");
        t = Clock::now();
        work<<<1, 128>>>(1000, out);
        check(cudaDeviceSynchronize(), "first kernel");
        double t_first = ms_since(t);
        t = Clock::now();
        work<<<1, 128>>>(1000, out);
        check(cudaDeviceSynchronize(), "second kernel");
        double t_second = ms_since(t);
        printf("cudaSetDevice %.1f ms, first kernel %.2f ms, second kernel %.3f ms, free %.0f of %.0f MiB\n",
               t_set, t_first, t_second, free0 / 1048576.0, total / 1048576.0);
        fflush(stdout);
        sleep(3);  // hold the context while nvidia-smi looks
        return 0;
    }
    check(cudaSetDevice(0), "set device");
    float *out;
    check(cudaMalloc(&out, 4096 * 128 * sizeof(float)), "malloc");
    void *buffer;  // 512 MiB that this process holds
    check(cudaMalloc(&buffer, 512u << 20), "buffer");
    work<<<1, 128>>>(1000, out);  // load the module before timing
    check(cudaDeviceSynchronize(), "warm-up");
    if (!strcmp(mode, "loop")) {
        cudaStream_t s;
        check(cudaStreamCreate(&s), "stream");
        auto t = Clock::now();
        loop(s, blocks, reps, iters, out);
        printf("pid %d: %d kernels of %d blocks in %.0f ms\n", getpid(), reps, blocks, ms_since(t));
    } else if (!strcmp(mode, "threads")) {
        cudaStream_t s[2];
        for (auto &x : s) check(cudaStreamCreateWithFlags(&x, cudaStreamNonBlocking), "stream");
        double each[2];
        auto t = Clock::now();
        std::thread a([&] { auto u = Clock::now(); loop(s[0], blocks, reps, iters, out); each[0] = ms_since(u); });
        std::thread b([&] { auto u = Clock::now(); loop(s[1], blocks, reps, iters, out); each[1] = ms_since(u); });
        a.join();
        b.join();
        printf("pid %d: two threads, %d kernels of %d blocks each, %.0f and %.0f ms, %.0f ms in all\n",
               getpid(), reps, blocks, each[0], each[1], ms_since(t));
    }
    return 0;
}"###;

/// The three scripts beside it, as run.
const SCRIPTS: &str = r#"# share.sh BLOCKS REPS: five runs each of one process alone, two processes at once, and two threads in one process.
b=$1
for i in 1 2 3 4 5; do ./multi loop $b $2; done
echo "--- two processes"
for i in 1 2 3 4 5; do ./multi loop $b $2 & ./multi loop $b $2 & wait; done
echo "--- two threads"
for i in 1 2 3 4 5; do ./multi threads $b $2; done

# mem.sh: two processes at once, and what nvidia-smi says each one holds.
./multi loop 240 40 & ./multi loop 240 40 & sleep 1
nvidia-smi --query-compute-apps=pid,process_name,used_memory --format=csv
nvidia-smi --query-gpu=memory.used,memory.total --format=csv
wait

# ctx.sh: five contexts, one at a time; nvidia-smi looks at the last one.
for i in 1 2 3 4; do ./multi ctx; done
./multi ctx & sleep 2
nvidia-smi --query-compute-apps=pid,process_name,used_memory --format=csv
wait"#;

/// `./multi enum` under five values, on laptopone.
const ENUM_RUN: &str = "CUDA_VISIBLE_DEVICES=(not set)
cudaGetDeviceCount: cudaSuccess, count 1
  device 0: NVIDIA GeForce RTX 3050 Ti Laptop GPU, PCI bus 1, 20 SMs, 3.68 GiB
cudaSetDevice(1): cudaErrorInvalidDevice
CUDA_VISIBLE_DEVICES=(empty)
cudaGetDeviceCount: cudaErrorNoDevice, count -1
cudaSetDevice(0): cudaErrorNoDevice
CUDA_VISIBLE_DEVICES=1
cudaGetDeviceCount: cudaErrorNoDevice, count -1
cudaSetDevice(0): cudaErrorNoDevice
CUDA_VISIBLE_DEVICES=0,1
cudaGetDeviceCount: cudaSuccess, count 1
  device 0: NVIDIA GeForce RTX 3050 Ti Laptop GPU, PCI bus 1, 20 SMs, 3.68 GiB
cudaSetDevice(1): cudaErrorInvalidDevice
CUDA_VISIBLE_DEVICES=1,0
cudaGetDeviceCount: cudaErrorNoDevice, count -1
cudaSetDevice(0): cudaErrorNoDevice";

/// `nvidia-smi topo -m` on laptopone (the legend's lines as printed).
const TOPO_RUN: &str = "        GPU0    CPU Affinity    NUMA Affinity   GPU NUMA ID
GPU0     X      0-15            0               N/A

Legend:

  X    = Self
  SYS  = Connection traversing PCIe as well as the SMP interconnect between NUMA nodes (e.g., QPI/UPI)
  NODE = Connection traversing PCIe as well as the interconnect between PCIe Host Bridges within a NUMA node
  PHB  = Connection traversing PCIe as well as a PCIe Host Bridge (typically the CPU)
  PXB  = Connection traversing multiple PCIe bridges (without traversing the PCIe Host Bridge)
  PIX  = Connection traversing at most a single PCIe bridge
  NV#  = Connection traversing a bonded set of # NVLinks";

/// `visible.rs`, run on the server.
const VISIBLE_RS: &str = r#"/// The nvidia-smi numbers a program sees, in its own order (its cuda:0, cuda:1, ...).
fn visible(var: Option<&str>, devices: usize) -> Vec<usize> {
    let Some(list) = var else {
        return (0..devices).collect(); // not set: all of them
    };
    let mut seen = Vec::new();
    for item in list.split(',').filter(|s| !s.is_empty()) {
        match item.trim().parse::<usize>() {
            Ok(i) if i < devices => seen.push(i),
            _ => break, // an invalid index hides it and everything after it
        }
    }
    seen
}"#;

/// What `visible.rs` printed for a node of four devices, and for one.
const VISIBLE_RUN: &str = "  (not set)  count 4  cuda:0 -> 0, cuda:1 -> 1, cuda:2 -> 2, cuda:3 -> 3
         \"\"  count 0  no device
        \"2\"  count 1  cuda:0 -> 2
      \"2,3\"  count 2  cuda:0 -> 2, cuda:1 -> 3
      \"3,2\"  count 2  cuda:0 -> 3, cuda:1 -> 2
  \"2,0,5,1\"  count 2  cuda:0 -> 2, cuda:1 -> 0
      \"1,0\"  count 2  cuda:0 -> 1, cuda:1 -> 0
one device, \"0\": count 1
one device, \"1\": count 0
one device, \"0,1\": count 1
one device, \"1,0\": count 0";

/// `./share.sh 1 50` on laptopone, cut: the second to fourth pair and the
/// last three thread runs are left out.
const SHARE_ONE: &str = "pid 409835: 50 kernels of 1 blocks in 335 ms
pid 409843: 50 kernels of 1 blocks in 284 ms
pid 409851: 50 kernels of 1 blocks in 284 ms
pid 409859: 50 kernels of 1 blocks in 284 ms
pid 409867: 50 kernels of 1 blocks in 284 ms
--- two processes
pid 409876: 50 kernels of 1 blocks in 559 ms
pid 409875: 50 kernels of 1 blocks in 559 ms
...
pid 409928: 50 kernels of 1 blocks in 560 ms
pid 409927: 50 kernels of 1 blocks in 560 ms
--- two threads
pid 409940: two threads, 50 kernels of 1 blocks each, 281 and 281 ms, 281 ms in all
pid 409950: two threads, 50 kernels of 1 blocks each, 281 and 281 ms, 281 ms in all
...";

/// `./mem.sh` and the last lines of `./ctx.sh` on laptopone.
const MEM_RUN: &str = "pid, process_name, used_gpu_memory [MiB]
410548, ./multi, 596 MiB
410549, ./multi, 596 MiB
memory.used [MiB], memory.total [MiB]
1206 MiB, 4096 MiB
pid 410548: 40 kernels of 240 blocks in 2096 ms
pid 410549: 40 kernels of 240 blocks in 2091 ms";
const CTX_RUN: &str =
    "cudaSetDevice 125.2 ms, first kernel 0.11 ms, second kernel 0.011 ms, free 3681 of 3771 MiB
cudaSetDevice 141.3 ms, first kernel 0.11 ms, second kernel 0.012 ms, free 3681 of 3771 MiB
cudaSetDevice 140.5 ms, first kernel 0.11 ms, second kernel 0.012 ms, free 3681 of 3771 MiB
cudaSetDevice 140.9 ms, first kernel 0.11 ms, second kernel 0.013 ms, free 3681 of 3771 MiB
cudaSetDevice 145.1 ms, first kernel 0.11 ms, second kernel 0.017 ms, free 3681 of 3771 MiB
pid, process_name, used_gpu_memory [MiB]
410448, ./multi, 84 MiB";

/// `plate.rs`'s output on the server.
const PLATE_RUN: &str = "through the host: 200 steps, 8192 bytes copied a step (4 rows of 512 cells), cells differing from the whole plate: 0
peer to peer    : 200 steps, 4096 bytes copied a step (2 rows of 512 cells), cells differing from the whole plate: 0";

/// The medians of five runs on laptopone, in ms: one process alone, each of
/// two processes at once, two threads of one process in all; for kernels
/// of one block and of 240.
const ONE_BLOCK: (f64, f64, f64) = (284.0, 559.5, 281.0);
const FULL_GPU: (f64, f64, f64) = (360.0, 747.5, 678.0);

/// LUMI-G's node, from its page: GCDs and cores available to jobs.
const LUMI_GCDS: u32 = 8;
const LUMI_CORES: u32 = 56;
/// The sweep question: cores a run's loader wants.
const SWEEP_CORES: u32 = 12;
/// The halo question: the plate's side.
const HALO_N: f64 = 8192.0;
/// The training lab's model: parameters, all-reduced in fp32.
const DDP_PARAMS: f64 = 4_231_176.0;

#[allow(clippy::too_many_lines)]
fn multi() -> Lesson {
    let (one_alone, one_pair, one_threads) = ONE_BLOCK;
    let (full_alone, full_pair, full_threads) = FULL_GPU;
    let runs_at_once = (LUMI_CORES / SWEEP_CORES).min(LUMI_GCDS);
    let halo_bytes = 2.0 * HALO_N * 4.0;
    let gib = 1_073_741_824.0;
    let host_ms = 2.0 * gib / (LINKS[1].1 * 1e9) * 1e3;
    let direct_ms = gib / (LINKS[3].1 * 1e9) * 1e3;
    let ring_ms = 2.0 * 3.0 / 4.0 * DDP_PARAMS * 4.0 / (LINKS[3].1 * 1e9) * 1e3;
    let edge = Split::new(&fig("mgpu-split")).smallest_win().unwrap_or(0);
    let edge_overlap = Split::new(&fig("mgpu-split").set("overlap", 1))
        .smallest_win()
        .unwrap_or(0);
    let big = Split::new(&fig("mgpu-split").set("n", 8192));
    let turns = [
        format!(
            "About {} ms: they use 2 SMs of 20 and the rest are idle",
            tidy(one_alone, 0)
        ),
        format!(
            "About {} ms: the GPU runs one process's kernels at a time and the two take turns",
            tidy(2.0 * one_alone, 0)
        ),
        format!(
            "About {} ms: the work is split between them",
            tidy(one_alone / 2.0, 0)
        ),
    ];
    Lesson::new("gpus", "multi", "More than one GPU in a machine", 30)
    .summary("Read a multi-GPU node from its topology, choose which devices a process sees and in what order, select a device in CUDA and PyTorch, pick among independent jobs, data parallelism, a split model and a split domain, price a transfer through the host against peer to peer, place processes near their GPU, and choose time slicing, MPS or MIG to share one GPU.")
    .text(
        r#"
**One host, several devices.** Every lesson so far had one GPU: laptopone's RTX 3050 Ti, with its own memory, joined to the CPU by a PCIe 3.0 ×8 link that *Host and device: transfers and pinned memory* measured at 6.68 GB/s. A **multi-GPU node** is the same picture repeated: one host with several devices, each with **its own memory**, each joined to the host by PCIe and perhaps to the others by a direct link, and each nearer to some of the CPU's cores and memory than to the rest. A kernel on one GPU computes on that GPU's memory; to use another GPU's data it must copy it, or read it across a link if the two devices allow it.

Your own case first, honestly. laptopone has one supported CUDA GPU. laptoptwo's MX150 is compute capability 6.1, which neither CUDA 13 nor PyTorch 2.15's wheels support (*Why a GPU: throughput against latency*), and laptopthree has none. **So nothing with two GPUs could be run for this lesson**: every multi-GPU command below is shown from the documentation, without output, and marked as not run, and every multi-GPU number is a model. What one GPU can show, it shows for real: how a process sees and selects devices, and what happens when two processes share the one GPU. This lesson is for the node you will use at work or at a centre such as SURF, and the lab's multi-GPU steps are marked for such a machine.
"#,
    )
    .text(&format!(
        r#"
**A real node.** JSC's *JUPITER Technical Overview* (last updated 26 June 2026) describes its booster: 5 884 nodes, and "Each Booster node features four GH200 superchips, i.e. four GPUs each closely attached to a partner CPU (via NVLink Chip-to-Chip)". Each GPU has 96 GB of HBM3 at 4 TB/s. Between GPUs: "Using NVLink4, one GPU can transmit data to any other GPU in a node with 150 GB/s per direction." Between a GPU and its own CPU, 450 GB/s a direction; between the CPUs, "dedicated CPU NVLink (cNVLink) connections, offering 100 GB/s bi-directional bandwidth". And to other nodes, "Four latest-generation InfiniBand NDR HCAs", 200 Gbit/s each: one network card a GPU.

Two more, from their own pages. Leonardo's booster at CINECA: 3 456 nodes, each one 32-core Intel Xeon Platinum 8358 and "4x NVIDIA Ampere100 custom, 64GiB HBM2e NVLink 3.0 (200 GB/s)". LUMI-G: one 64-core AMD EPYC 7A53, of which 56 cores are available to jobs, and four AMD MI250X, each two dies (GCDs) that "is considered as two GPUs": 8 GPUs of 64 GB a node, joined by Infinity Fabric links of 100 or 200 GB/s bidirectional, and a CPU in four NUMA nodes. LUMI's GPUs are AMD's, so there the tools are HIP and `rocm-smi`; the ideas of this lesson carry over. SURF's pages on Snellius's GPU nodes asked for a login and were not read; its A100 and H100 partitions were named in the first lesson.

**NVLink** is NVIDIA's direct link between GPUs. Its page gives the fourth generation (Hopper) 900 GB/s a GPU; the A100 page gives the A100 SXM "NVLink: 600 GB/s" beside "PCIe Gen4: 64 GB/s", and the H100 SXM 900 GB/s beside "PCIe Gen5: 128GB/s". Those are figures for a GPU's links together, and the NVLink page calls its sixth-generation 3 TB/s figure bidirectional; JSC's per-direction figure for one GPU to another, 150 GB/s, is the one this lesson's models use. Against laptopone's {} GB/s, a direct link is about {} times faster.
"#,
        tidy(LINKS[0].1, 2),
        tidy(LINKS[3].1 / LINKS[0].1, 0),
    ))
    .multi(
        "own",
        "On a JUPITER booster node, which of these hold?",
        &[
            "Each GPU has its own memory: a kernel on GPU 0 uses GPU 1's data by a copy, or by reading it across a link once the devices allow it",
            "The four GPUs are one device with 384 GB, which CUDA allocates from as one pool",
            "Each GPU is closely attached to one CPU, and a thread on another CPU reaches it over one more link",
            "One GPU can send to any other GPU of the node at 150 GB/s in each direction",
            "A copy from one GPU to another always passes through a CPU's memory",
        ],
        &[0, 2, 3],
        "Four devices, four memories. CUDA numbers them 0 to 3 and allocates on whichever is current; nothing makes them one pool. The CUDA guide (3.4.2.2) lets a kernel read another device's memory only when `cudaDeviceCanAccessPeer` says the topology allows it and `cudaDeviceEnablePeerAccess` has been called.\n\nThe CPU side is not uniform either: each GPU has a partner CPU over NVLink Chip-to-Chip, and the CPUs reach each other's over cNVLink, so a thread on the wrong CPU adds a hop. And the last option is what NVLink is for: with peer access, a copy between two GPUs \"no longer need[s] to be staged through the host\" (guide, 3.4.2.1).",
    )
    .text(&format!(
        r#"
**Seeing them.** `nvidia-smi -L` lists "each of the NVIDIA GPUs in the system, along with their UUIDs", and `nvidia-smi topo -m` "Displays a matrix of connections between all GPUs and NICs", with each GPU's CPU and NUMA affinity. On laptopone the matrix has one row:

```
{TOPO_RUN}
```

On a node with several GPUs each pair gets an entry: `NV4` for four bonded NVLinks, `PIX` or `PXB` for PCIe switches (the driver's legend says bridges), `NODE` and `SYS` for paths through the CPU's own interconnects, slowest last. Read that matrix before placing anything.

**Which devices a program sees.** The CUDA Programming Guide v13.2 (5.2.1.1) on `CUDA_VISIBLE_DEVICES`: it "controls which GPU devices are visible to a CUDA application and in what order they are enumerated". Not set, all are visible; "set to an empty string, no GPU devices are visible". The integers "correspond to the ordinal number of the GPU in the system, as determined by `nvidia-smi`" (UUIDs from `nvidia-smi -L` work too), and the program numbers what it sees from 0 in the order listed. "If an invalid index is encountered, only devices with indices that appear before the invalid index in the list are visible." Those rules as a small program (`visible.rs`, run on this server for a node of four devices and for one):

```rust
{VISIBLE_RS}
```

```
{VISIBLE_RUN}
```

The last four lines are what laptopone itself answered. `multi.cu` (in the task further down) asks the runtime under each value:

```
{ENUM_RUN}
```

`cudaErrorNoDevice` (100) "indicates that no CUDA-capable devices were detected"; `cudaErrorInvalidDevice` (101), that "the device ordinal supplied by the user does not correspond to a valid CUDA device". With `1,0` on a one-GPU machine the first index is already invalid, so nothing is visible, as the guide says.
"#
    ))
    .number(
        "count",
        "A node has four GPUs, 0 to 3 in `nvidia-smi`. A job starts with `CUDA_VISIBLE_DEVICES=2,0,5,1`. What does `torch.cuda.device_count()` print?",
        2.0,
        "devices",
        "2. The list is read from the left: 2 is valid and becomes `cuda:0`, 0 is valid and becomes `cuda:1`, and 5 is not a device of this node, so it and everything after it are dropped, device 1 included. The guide: \"The device count returned by the `cudaGetDeviceCount()` API includes only the visible devices\", and PyTorch 2.15's `device_count()` applies the same rule itself: before CUDA starts it parses the variable with NVML and stops at the first index the node does not have (`torch/cuda/__init__.py` at v2.15.0).\n\nThe tempting answers are 3 (skipping the bad index and going on) and 4 (counting the list). A typo in this variable does not fail loudly: the job simply runs on fewer GPUs, and `cuda:1` is physical device 0.",
    )
    .hint("Walk the list from the left and stop at the first index the node does not have.")
    .figure(
        fig("mgpu-visible"),
        "Four GPUs, numbered 0 to 3 as `nvidia-smi` numbers them (by PCI bus); in this model GPU 3 is a newer, faster card than the other three, the model's choice. Two jobs start on the node; each uses every device it sees. Pick each job's `CUDA_VISIBLE_DEVICES` and the enumeration order. The guide (5.2.1.1) says a set list names GPUs \"as determined by nvidia-smi\", in its own order; `CUDA_DEVICE_ORDER` has two values, `FASTEST_FIRST` (\"using a simple heuristic\", the default) and `PCI_BUS_ID`. The guide does not say how the two combine, and Slurm's page says CUDA's numbers match `nvidia-smi`'s only under `PCI_BUS_ID`. This model takes the guide's sentence literally: the order changes only where the variable is not set, with ties kept in bus order. On a node with mixed cards, set `CUDA_DEVICE_ORDER=PCI_BUS_ID` (or name GPUs by UUID) and the two readings agree. Try also: without setting the variable, make job A's `cuda:0` the fourth device.",
    )
    .goal(
        "apart",
        "Start two jobs of two GPUs each that never share a device.",
        fig("mgpu-visible"),
        "a=2&b=2&collide=0",
        "`0,1` for one job and `2,3` (or `3,2`) for the other. Each job then counts 2 devices and calls them `cuda:0` and `cuda:1`; neither can see, let alone allocate on, the other's. This is how a scheduler keeps jobs apart, and Slurm does exactly this: its `gres` page (25.11) says \"the environment variable `CUDA_VISIBLE_DEVICES` is set for each job step to determine which GPUs are available for its use on each node\", and when the job is also fenced into a cgroup holding only, say, `/dev/nvidia1`, \"the job's value of `CUDA_VISIBLE_DEVICES` will be set to a value of \"0\"\": the numbers inside a job are the job's own.\n\nLeaving either variable unset is the classic collision: that job sees all four and a library that grabs every visible GPU takes the other job's too. And ordering matters: under the default `FASTEST_FIRST`, the unset job's `cuda:0` is GPU 3 here, not GPU 0. Slurm's page says NVML numbers by PCI bus ID and that matching CUDA needs `CUDA_DEVICE_ORDER=PCI_BUS_ID`; set it on nodes with mixed cards, so that `nvidia-smi`, Slurm and your program mean the same GPU by the same number.",
    )
    .hint("Give both jobs a list of two devices, with no number in common.")
    .text(&format!(
        r#"
**Selecting a device, and what a context costs.** In CUDA the guide (3.4.1.2): "Device memory allocations and kernel launches are made on the current device", and "Until a call to `cudaSetDevice()` is made by the host thread, the current device defaults to device 0." The current device belongs to a host thread, and the runtime keeps one **primary context** a device in each process, "shared among all the host threads of the application" (2.1.6); "As of CUDA 12.0, the `cudaInitDevice` and `cudaSetDevice` calls initialize the runtime and the primary" context. Streams belong to a device: "A kernel launch will fail if it is issued to a stream that is not associated to the current device", while "A memory copy will succeed" (3.4.1.3). The usual loop over a node's GPUs, from those calls (not run: it needs two GPUs):

```cpp
int n = 0;
cudaGetDeviceCount(&n);
for (int d = 0; d < n; d++) {{
    cudaSetDevice(d);                       // current for this host thread
    cudaMalloc(&buf[d], bytes);             // lands on device d
    cudaStreamCreate(&s[d]);                // belongs to device d
    work<<<blocks, 128, 0, s[d]>>>(iters, buf[d]);
}}
```

In PyTorch 2.15 the device is part of the tensor: `torch.device('cuda:0')`. `torch.cuda` also keeps a currently selected GPU, and "all CUDA tensors you allocate will by default be created on that device" unless you name another (CUDA semantics). "Cross-GPU operations are not allowed by default, with the exception of `copy_()` and other methods with copy-like functionality such as `to()` and `cuda()`." `torch.cuda.set_device`'s page: "Usage of this function is discouraged in favor of device. In most cases it's better to use CUDA_VISIBLE_DEVICES environmental variable."

A context is not free. `./multi ctx` on laptopone, five runs one after another, then `nvidia-smi` while the last held its context:

```
{CTX_RUN}
```

About 140 ms for `cudaSetDevice` to create the context (125 to 145); 84 MiB of the GPU's memory in `nvidia-smi` for a process that had allocated 2 MiB (`cudaMemGetInfo` already showed 90 MiB gone before the first allocation); and a first kernel ten times slower than the second. CUDA has loaded modules lazily by default since 12.3 (guide, 4.7), which is the likely reason: a kernel's code is loaded when it is first needed. A process a GPU pays this once; a process that touches every GPU of a node, because nothing limited what it could see, pays it on each.
"#
    ))
    .choice(
        "turns",
        &format!(
            "Predict before the run. On laptopone, `./multi loop 1 50` launches 50 kernels of one block each, which keep 1 of the GPU's 20 SMs busy, and takes about {} ms alone. Two copies start at the same moment, as two processes. About how long does each take?",
            tidy(one_alone, 0),
        ),
        &[
            turns[0].as_str(),
            turns[1].as_str(),
            turns[2].as_str(),
            "The second fails: one GPU serves one process at a time",
        ],
        1,
        &format!(
            "About twice as long: {} ms each in the run below, against {} alone. NVIDIA's MPS documentation describes the default: \"The GPU also has a time sliced scheduler to schedule work from work queues belonging to different CUDA contexts\", and \"Work launched to the compute engine from work queues belonging to different CUDA contexts cannot execute concurrently.\" Two processes are two contexts, so their kernels take turns, however few SMs each one uses: 19 of the 20 SMs would sit idle the whole time.\n\nNothing fails: in the default compute mode, by the nvidia-smi documentation, multiple contexts are allowed on a device. And the same work as two threads of ONE process, each with its own stream, took {} ms in all: one context, so the two kernels ran side by side.",
            tidy(one_pair, 0),
            tidy(one_alone, 0),
            tidy(one_threads, 0),
        ),
    )
    .task(&format!(
        r#"
**On laptopone: two processes against two threads.** In a folder of its own, with the toolkit of *Writing and launching a kernel* (`. ~/learn-compute/cuda/env.sh`), save `multi.cu`:

```cpp
{MULTI_CU}
```

and the three scripts (make them executable with `chmod +x`):

```bash
{SCRIPTS}
```

Build and run, on mains power, with `nvidia-smi` showing no other process on the GPU first:

```bash
nvcc -O2 -arch=sm_86 -std=c++17 -o multi multi.cu
./multi enum; for v in "" 1 0,1 1,0; do CUDA_VISIBLE_DEVICES=$v ./multi enum; done
./share.sh 1 50
./share.sh 240 15
./mem.sh
./ctx.sh
```

On laptopone, RTX 3050 Ti Laptop GPU, CUDA 13.2, `./share.sh 1 50` printed (cut where marked):

```
{SHARE_ONE}
```

The medians of five runs, about, on laptopone (the first run of each set was the slowest each time; the median is not moved by it):

```
                     kernels of 1 block    kernels of 240 blocks (every SM)
one process alone          {} ms                  {} ms
each of two processes      {} ms                  {} ms
two threads, in all        {} ms                  {} ms
```

Two processes doubled the time at both sizes: {}× with one block, {}× with every SM busy. Two threads of one process overlapped completely when each kernel needed one SM, and still did a little better than taking turns when each kernel filled the GPU ({}×), likely because one stream's next kernel could start while the other's last blocks were finishing. And memory, from `./mem.sh`:

```
{MEM_RUN}
```

Each process held its 512 MiB buffer plus its own context, 596 MiB in all, and nothing stops one from taking memory the other needs. Time slicing is the single-GPU face of sharing: it shares time, not the device. On laptoptwo the MX150 is not supported by CUDA 13.2; on the Mac there is no CUDA.
"#,
        tidy(one_alone, 0),
        tidy(full_alone, 0),
        tidy(one_pair, 0),
        tidy(full_pair, 0),
        tidy(one_threads, 0),
        tidy(full_threads, 0),
        tidy(one_pair / one_alone, 2),
        tidy(full_pair / full_alone, 2),
        tidy(full_threads / full_alone, 2),
    ))
    .text(&format!(
        r#"
**Four ways to use several GPUs**, simplest first.

1. **Independent jobs, one a device.** A hyperparameter sweep of 40 runs that each fit on one GPU is 40 jobs, each started with its own `CUDA_VISIBLE_DEVICES` (by hand, or by Slurm's `--gpus-per-task=1`, which by its 25.11 page "will implicitly set --tres-bind=gres/gpu:per_task:<gpus_per_task>"). No communication, so it scales perfectly until something shared runs out: the node's cores for loaders, its memory, its disk. Often the right answer.
2. **One model replicated, the data split**: data-parallel training with DDP, which *Data parallelism: averaging gradients* owns. PyTorch's CUDA semantics say it plainly: "Most use cases involving batched inputs and multiple GPUs should default to using DistributedDataParallel". Its gradients are averaged by an all-reduce, in NCCL on GPUs (2.32.3: "inter-GPU communication primitives that are topology-aware", over "PCIe, NVLINK, InfiniBand Verbs, and IP sockets").
3. **One model split across devices**, because it does not fit in one. Hugging Face Accelerate's Big Model Inference page: `device_map="auto"` "automatically fills all available space on the GPU(s) first, then the CPU, and finally, the hard drive", and "only one GPU will be active at any given moment", since each GPU waits for the previous one's output. What crosses a step is the activations at each boundary between devices, not the weights.
4. **One array split across devices**: domain decomposition with a halo exchange, the picture of *Domain decomposition and halo exchange* with GPUs in place of ranks. Each GPU owns a part of the plate and swaps edge rows with its neighbours every step.

**What bends the curve** when one node's GPUs are added to a job is the subject of *Reading a scaling curve and finding the wall*; on a node the usual suspects are the loader's CPU cores divided among more processes (the training lab's loader on laptopone gained little past 16 workers), PCIe lanes shared by GPUs behind one switch, and the all-reduce. As a model: the training lab's 16.1 MiB of fp32 gradient, ring all-reduced over four GPUs at JUPITER's 150 GB/s a direction, takes 2 × 3/4 × 16.9 MB ÷ 150 GB/s ≈ {} ms a step; across the laptops' cable it added 148 ms. And a node has **power and cooling** limits by design: laptopone's GPU held at its 60 W cap in *Profiling a GPU program*, and four GPUs at their caps in one chassis set its supply and its airflow. A GPU that throttles becomes the straggler every synchronised step waits for.
"#,
        tidy(ring_ms, 2),
    ))
    .number(
        "sweep",
        &format!(
            "A sweep runs on LUMI-G nodes: {} GPUs (GCDs) and {} cores for jobs a node, by LUMI's page. Each run takes one GPU and wants {} cores for its loader. How many runs fit on one node at once?",
            LUMI_GCDS, LUMI_CORES, SWEEP_CORES,
        ),
        f64::from(runs_at_once),
        "runs",
        &format!(
            "{}. The GPUs would allow {}, but {} ÷ {} = {} runs' worth of cores, rounded down. The cores bind, and {} of the {} GPUs sit idle unless the loader can do with less: at 7 cores a run, the {} ÷ {} = 7 that LUMI's own binding examples use, all 8 fit.\n\nThe tempting answer is the number of GPUs. A node is a bundle of GPUs, cores, memory and network, and the sweep packs on whichever runs out first: measure what a run's loader needs (the training lab's way) before asking for a node.",
            runs_at_once,
            LUMI_GCDS,
            LUMI_CORES,
            SWEEP_CORES,
            tidy(f64::from(LUMI_CORES) / f64::from(SWEEP_CORES), 2),
            LUMI_GCDS - runs_at_once,
            LUMI_GCDS,
            LUMI_CORES,
            LUMI_GCDS,
        ),
    )
    .hint("Work out how many runs the GPUs allow and how many the cores allow; the smaller wins.")
    .text(
        r#"
**NUMA and affinity.** *Data parallelism with Rayon and OpenMP* placed a page on the NUMA node of the thread that first touched it. A GPU adds a third party: it hangs off one socket's PCIe, so a copy between it and memory on the other socket crosses the link between sockets too (`SYS` in the matrix). Keep each process's threads, its loader and its pinned buffers on its GPU's NUMA node. The matrix gives the node: its "CPU Affinity" and "NUMA Affinity" columns (laptopone's: cores 0 to 15, node 0, its only one). Then bind:

```bash
numactl --cpunodebind=0 --membind=0 python train.py      # threads on node 0's cores, memory from node 0
srun --ntasks-per-node=4 --gpus-per-task=1 --gpu-bind=closest python train.py
```

`numactl`'s manual: `--cpunodebind` will "Only execute command on the CPUs of nodes", `--membind` "Only allocate memory from nodes". Slurm 25.11's `closest` will "Bind each task to the gres(s) which are closest", and `single:<tasks_per_gres>` is "Like closest, except that each task can only be bound to a single gres". Node layouts are not always tidy: LUMI's page warns that "there is no direct correlation between the GPU (GCD) numbering and the NUMA node numbering" (GCDs 0 and 1 sit on NUMA node 3) and gives its own line, `srun --cpus-per-task=7 --gpu-bind=map:4,5,2,3,6,7,0,1 --gres-flags=allow-task-sharing <app> <args>`. None of these lines was run: there is no such node here.
"#,
    )
    .figure(
        fig("mgpu-topo"),
        "A model node with a stated topology: two sockets, NUMA node 0 (cores 0 to 31) and NUMA node 1 (cores 32 to 63); GPUs 0 and 1 behind one PCIe switch on node 0, GPUs 2 and 3 behind another on node 1. Its matrix: GPU 0 to 1 and GPU 2 to 3 are PIX, every other pair SYS. Four processes run a plate in strips, P0 next to P1, P1 to P2, P2 to P3. Pick a process, then its GPU and the NUMA node of its threads and loader. Each process's host copies are local (on its GPU's node) or cross the socket link; each neighbour exchange takes the matrix's path. At the start every process was launched without binding, and the scheduler of this model put all their threads on node 0.",
    )
    .goal(
        "numa",
        "Place the four processes so that each has its own GPU, every process's threads are on its GPU's NUMA node, and only one neighbour exchange crosses between sockets.",
        fig("mgpu-topo"),
        "local=4&shared=0&sys=1",
        "P0 on GPU 0 and P1 on GPU 1 with node 0's cores, P2 on GPU 2 and P3 on GPU 3 with node 1's. Every copy to and from the host stays on one socket, and of the three exchanges only P1 to P2 crosses (SYS); the other two stay under one switch (PIX). One crossing is the least possible: four strips on two sockets must cross the boundary somewhere.\n\nTwo placements that look fine are not: putting all threads on node 0 (the start) makes the host copies of P2 and P3 cross the socket link every step; and keeping the threads right but giving P1 GPU 2 and P2 GPU 1 makes all three exchanges SYS. On a real node `nvidia-smi topo -m` gives the matrix, and `--gpu-bind=closest` or `numactl` does the binding.",
    )
    .hint("Two processes a socket: give each the GPU under its own socket, keep neighbours P0 and P1 on one switch, P2 and P3 on the other.")
    .text(&format!(
        r#"
**Moving data between devices.** Two ways, by the guide (3.4.2.1): through the host, a copy down to host memory and another up; or **peer to peer**, with `cudaMemcpyPeer(dst, dstDevice, src, srcDevice, count)`, which "Copies memory from one device to memory on another device". "If peer-to-peer access is enabled between two devices", by `cudaDeviceCanAccessPeer` and `cudaDeviceEnablePeerAccess` (whose access "is unidirectional"), such copies "no longer need to be staged through the host", and on systems without NVSwitch "each device can support a system-wide maximum of eight peer connections". Under unified addressing, plain `cudaMemcpy` with `cudaMemcpyDefault` works out the direction from the pointers (2.4.1). In PyTorch it is `y = x.to("cuda:1")`. None of this ran here.

The cost is the link's. 1 GiB through the host over two PCIe 4.0 ×16 links at their 31.5 GB/s ceiling, one copy after the other: 2 × 1.074 ÷ 31.5 = {} ms. Directly over JUPITER's NVLink at 150 GB/s a direction: {} ms.

The halo exchange of the heat plate, with threads standing for two devices on this server: each "device" is a thread with arrays of its own, and every exchange is an explicit copy, either into a host buffer and out again, or straight into the other's halo. `plate.rs` (512 × 512 `f32`, 200 steps, rustc 1.99.1 `-O`) checks the split plate against the whole plate, cell by cell:

```
{PLATE_RUN}
```

Same answer to the bit, and twice the bytes on the links through the host: each edge row crosses two links instead of one. A row is 512 × 4 = 2 048 bytes: small. What the stand-in cannot show is time, which the next figure models.
"#,
        tidy(host_ms, 1),
        tidy(direct_ms, 2),
    ))
    .number(
        "halobytes",
        &format!(
            "A {} × {} plate of `f32` is split into two strips, one a GPU, with a halo one row deep. How many bytes cross between the two GPUs each step, both directions together?",
            grouped(HALO_N as u128),
            grouped(HALO_N as u128),
        ),
        halo_bytes,
        "bytes",
        &format!(
            "{}. Each GPU sends its edge row to the other: {} cells × 4 bytes = {} bytes, twice. Through the host each of those rows crosses two PCIe links, so the links carry {} bytes, as `plate.rs` counted at 512.\n\nAgainst the work: each GPU updates {} cells a step, about {} MB read and written at 8 bytes a cell. The halo is 1/{} of the plate's cells on each GPU: surface against volume, as in *Domain decomposition and halo exchange*, and the reason a large plate splits well.",
            grouped(halo_bytes as u128),
            grouped(HALO_N as u128),
            grouped((HALO_N * 4.0) as u128),
            grouped((halo_bytes * 2.0) as u128),
            grouped((HALO_N * HALO_N / 2.0) as u128),
            tidy(HALO_N * HALO_N / 2.0 * 8.0 / 1e6, 0),
            grouped((HALO_N / 2.0) as u128),
        ),
    )
    .figure(
        fig("mgpu-split"),
        &format!(
            "A model, not a measurement. An N × N plate of `f32`, one step of the five-point stencil, on one GPU or split in two strips. A GPU's step is memory bound: 8 bytes a cell (each cell read and written once, its neighbours from the cache) at {} GB/s, the bound *Coalescing, occupancy and other reasons a kernel is slow* computed for laptopone, plus a fixed {} µs a step for the launch, the model's choice. The exchange: through the host, each GPU copies its edge row down and the other's up, the two GPUs' links working at once; peer to peer, one copy each way at once. Every copy costs a fixed {} µs (the transfers lesson's model) plus its bytes over the link. The links: laptopone's measured {} GB/s, PCIe 4.0 ×16 at {} GB/s, and JUPITER's NVLink at {} GB/s a direction. With overlap, the exchange runs beside the update of the interior rows.",
            tidy(GPU_BW, 0),
            tidy(LAUNCH_US, 0),
            tidy(ALPHA_US, 0),
            tidy(LINKS[0].1, 2),
            tidy(LINKS[1].1, 1),
            tidy(LINKS[3].1, 0),
        ),
    )
    .goal(
        "edge",
        "Through the host on laptopone's link, without overlap: find the smallest plate on which two GPUs beat one.",
        fig("mgpu-split"),
        "link=0&overlap=0&edge=1",
        &format!(
            "N = {}. Two GPUs save half the update, N² × 8 ÷ 2 bytes at {} GB/s, and pay the exchange, 2 × ({} µs + 4N bytes ÷ {} GB/s). They break even near N = {}, and at the slider's steps of 128 the first plate past it is {}.\n\nLook at what the exchange costs there: almost all of it is the two fixed {} µs, not the bytes. A row of {} floats takes {} µs on the link. That is why a faster link barely moves the edge for small plates, and why overlap does: with the exchange hidden behind the interior, two GPUs win from N = {}. On a large plate the halo hardly matters at all: at N = 8 192 two GPUs are {}× as fast as one even through the host.",
            edge,
            tidy(GPU_BW, 0),
            tidy(ALPHA_US, 0),
            tidy(LINKS[0].1, 2),
            tidy(Split::break_even(0), 0),
            edge,
            tidy(ALPHA_US, 0),
            grouped(u128::from(edge)),
            tidy(f64::from(edge) * 4.0 / (LINKS[0].1 * 1e3), 2),
            edge_overlap,
            tidy(big.speedup(), 2),
        ),
    )
    .hint("Start at 128 and raise N until the readout says two GPUs are faster; then check that one step lower they are not.")
    .text(
        r#"
**Sharing one GPU between processes.** Three ways, each from its documentation.

- **Time slicing**, the default you measured. The MPS documentation (Architecture): "The GPU also has a time sliced scheduler to schedule work from work queues belonging to different CUDA contexts". The GPU Operator, which hands out one GPU to several Kubernetes pods this way, warns: "Unlike Multi-Instance GPU (MIG), there is no memory or fault-isolation between replicas, but for some workloads this is better than not being able to share at all."
- **MPS**, the Multi-Process Service (documentation of 11 November 2026): a server process that is "the clients' shared connection to the GPU", so that "kernel launches from different processes" can "run concurrently". On Volta and later, "MPS client processes have fully isolated GPU address spaces", and a client's memory and share of threads can be capped (`CUDA_MPS_PINNED_DEVICE_MEM_LIMIT`, `CUDA_MPS_ACTIVE_THREAD_PERCENTAGE`; "Setting the limit does not reserve dedicated resources"). But a fatal GPU fault in one Volta MPS client "will be reported to all the clients running on the subset of GPUs in which the fatal fault is contained": every client on that GPU sees it. One server serves "up to 60 client CUDA contexts per-device". Its control daemon is `nvidia-cuda-mps-control -d`, stopped with `echo quit | nvidia-cuda-mps-control`; on a single-user system it "must be launched with the same user ID as that of the client process". It was not run for this lesson: the documentation names no GeForce support and recommends exclusive-process mode, which needs root to set.
- **MIG**, Multi-Instance GPU (User Guide, 4 November 2026): "supported on GPUs starting with the NVIDIA Ampere generation" on the models its table lists (A100, A30, H100, H200, Blackwell's B200 and others; no GeForce card), it cuts one GPU into instances in which "the on-chip crossbar ports, L2 cache banks, memory controllers, and DRAM address busses are all assigned uniquely", "with fault isolation". An A100 40GB offers `1g.5gb` (an eighth of the memory, a seventh of the SMs, up to 7 of them), `1g.10gb`, `2g.10gb`, `3g.20gb`, `4g.20gb` and `7g.40gb`; on the 80 GB card the names double (`1g.10gb` and so on). Each instance is a device with a UUID `MIG-<UUID>` for `CUDA_VISIBLE_DEVICES`.

A scheduler hands these out as resources: Slurm's `gres` page knows `gres/mps`, and `gres/shard`, which "does not fence the processes running on the GPU". The course on schedulers takes it from there.
"#,
    )
    .figure(
        fig("mgpu-share"),
        "One A100 40GB and three jobs: A, an inference server holding 4 GB; B, a training run holding 18 GB; C, a notebook holding 3 GB. Pick how the GPU is shared and what happens to B. Under MIG the GPU is cut into 2g.10gb for A, 3g.20gb for B, 1g.5gb for C and one 1g.5gb left free, the figure's choice of partition. Under time slicing and MPS no memory limit is set. The outcomes follow the documented rules quoted above: what each job may use, and what B's event does to A and C.",
    )
    .goal(
        "isolate",
        "Find the way of sharing under which a fatal fault in B leaves A and C running.",
        fig("mgpu-share"),
        "event=fault&others=ok",
        "MIG. Each instance has its own memory controllers, cache banks and SMs, and the User Guide promises \"fault isolation for different clients\": B's fault ends B and nothing else. Under MPS the documentation is explicit the other way: the fault \"will be reported to all the clients\" on that GPU, so A and C get the error too, and the server recreates its contexts only after every client on that GPU has exited. Under time slicing NVIDIA documents no fault isolation (its GPU Operator page says so of time-sliced replicas); the figure marks A and C as not isolated, not as hit.\n\nThe same holds for memory: when B grows by 20 GB, under time slicing and MPS it takes whatever is free, 15 GB here, and fails; had A wanted to grow first, A would have failed. Under MIG B fails at its own 20 GB and A's 10 GB stay A's. MPS is the right way for many small inference processes that each use little of the GPU: their kernels run at once, as two threads did on laptopone, without MIG's seven-instance limit.",
    )
    .hint("Which of the three gives each job its own memory controllers?")
    .number(
        "unused",
        "An A100 80GB is cut into seven `1g.10gb` instances, each an eighth of the memory. How many GB of the 80 belong to no instance?",
        10.0,
        "GB",
        "10. Seven instances of 80 ÷ 8 = 10 GB hold 70 GB, and the eighth eighth is in none. The memory is cut in eighths, the SMs in sevenths (each `1g` instance gets a seventh), and the User Guide's table gives 7 as the most instances of that profile, so one eighth stays unused in this layout. Picking instances is fitting jobs into slots whose sizes the hardware fixes: a 12 GB job does not fit a `1g.10gb` and takes a `1g.20gb` or a `2g.20gb`, a quarter of the memory.",
    )
    .hint("Each instance has an eighth of the memory; count how many eighths seven instances use.")
    .text(
        r#"
**What you can do now**

- Describe a multi-GPU node: its devices, their memories, PCIe and NVLink, the NUMA nodes and network cards, from a centre's own page and from `nvidia-smi topo -m`.
- Say which physical GPU a process's `cuda:1` is from `CUDA_VISIBLE_DEVICES` and `CUDA_DEVICE_ORDER`, including the invalid index that silently hides the rest, and keep two jobs apart.
- Select a device with `cudaSetDevice` or a `torch.device`, and know what a context costs on laptopone: about 140 ms and some 80 MiB of its memory.
- Choose among independent jobs, DDP, a split model and a split domain, and size a sweep by GPUs and cores.
- Price a transfer through the host against peer to peer, count a halo's bytes, and say when a split plate pays.
- Place processes and their loaders on their GPU's NUMA node with `numactl` or Slurm's `--gpu-bind`.
- Choose time slicing, MPS or MIG by what each isolates, and predict what two processes on one GPU do to each other's time and memory.

This was the course's last lesson. Next: the lab, A kernel, a profile, a repair, and then the build, CUDA kernels, profiled.
"#,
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

/// `value` to at most `places` decimals, no trailing zeros, a true minus.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        return "0".to_owned();
    }
    text.replace('-', "−")
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

// Which devices a job sees.

/// The values a job's `CUDA_VISIBLE_DEVICES` can take in the figure; `None`
/// is "not set".
const VALUES: [Option<&str>; 10] = [
    None,
    Some(""),
    Some("0"),
    Some("3"),
    Some("0,1"),
    Some("2,3"),
    Some("3,2"),
    Some("1,0"),
    Some("2,0,5,1"),
    Some("0,1,2,3"),
];

/// The two orders `CUDA_DEVICE_ORDER` names.
const ORDERS: [&str; 2] = ["FASTEST_FIRST", "PCI_BUS_ID"];

/// The model node's devices, in `nvidia-smi` order, and which is newer.
const NEWER: usize = 3;

/// The `nvidia-smi` numbers a job sees, as its `cuda:0`, `cuda:1`, …
fn visible(value: Option<&str>, fastest: bool) -> Vec<usize> {
    let Some(list) = value else {
        let mut all: Vec<usize> = (0..4).collect();
        if fastest {
            all.sort_by_key(|&d| usize::from(d != NEWER));
        }
        return all;
    };
    let mut seen = Vec::new();
    for item in list.split(',').filter(|s| !s.is_empty()) {
        match item.trim().parse::<usize>() {
            Ok(i) if i < 4 => seen.push(i),
            _ => break,
        }
    }
    seen
}

/// Two jobs on a node of four GPUs.
#[derive(Clone, Debug)]
pub struct Visible {
    /// 0 for `FASTEST_FIRST` (the default), 1 for `PCI_BUS_ID`.
    order: usize,
    /// Each job's value, an index into [`VALUES`].
    jobs: [usize; 2],
}

impl Visible {
    pub fn new(spec: &FigureSpec) -> Self {
        let last = VALUES.len() as u32 - 1;
        Self {
            order: stop(spec.number("order", 0.0), 0, 1) as usize,
            jobs: [
                stop(spec.number("a", 0.0), 0, last) as usize,
                stop(spec.number("b", 0.0), 0, last) as usize,
            ],
        }
    }

    pub fn seen(&self, job: usize) -> Vec<usize> {
        visible(VALUES[self.jobs[job]], self.order == 0)
    }

    fn shared(&self) -> Vec<usize> {
        let b = self.seen(1);
        self.seen(0).into_iter().filter(|d| b.contains(d)).collect()
    }

    fn shown(job: usize) -> String {
        match VALUES[job] {
            None => "not set".to_owned(),
            Some("") => "\"\" (empty)".to_owned(),
            Some(v) => v.to_owned(),
        }
    }

    fn sentence(&self, job: usize) -> String {
        let name = ["A", "B"][job];
        let seen = self.seen(job);
        let var = Self::shown(self.jobs[job]);
        if seen.is_empty() {
            return format!("Job {name} ({var}) sees no device");
        }
        let map: Vec<String> = seen
            .iter()
            .enumerate()
            .map(|(i, d)| format!("cuda:{i} is GPU {d}"))
            .collect();
        format!("Job {name} ({var}) sees {}: {}", seen.len(), map.join(", "))
    }
}

impl Figure for Visible {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let dev_x = |d: usize| 8.0 + d as f64 * 98.0;
        let shared = self.shared();
        for d in 0..4 {
            let class = if shared.contains(&d) {
                "lf-fill-bad"
            } else {
                "lf-c2"
            };
            svg.rect((dev_x(d), 116.0, 90.0, 52.0), 6.0, class);
            svg.text(
                (dev_x(d) + 45.0, 138.0),
                "lf-mid lf-bold",
                &format!("GPU {d}"),
            );
            svg.text(
                (dev_x(d) + 45.0, 156.0),
                "lf-mid lf-small",
                if d == NEWER { "newer" } else { "older" },
            );
            if shared.contains(&d) {
                svg.text(
                    (dev_x(d) + 45.0, 184.0),
                    "lf-mid lf-small lf-bad",
                    "A and B",
                );
            }
        }
        for (job, (label_y, box_y, edge_y)) in [(16.0, 30.0, 54.0), (292.0, 236.0, 236.0)]
            .iter()
            .enumerate()
        {
            let name = ["A", "B"][job];
            svg.text(
                (8.0, *label_y),
                "lf-small lf-bold",
                &format!(
                    "Job {name}: CUDA_VISIBLE_DEVICES {}",
                    Self::shown(self.jobs[job])
                ),
            );
            let seen = self.seen(job);
            if seen.is_empty() {
                svg.text(
                    (200.0, box_y + 16.0),
                    "lf-mid lf-small lf-muted",
                    "no device visible",
                );
            }
            for (i, d) in seen.iter().enumerate() {
                let x = 8.0 + i as f64 * 98.0;
                svg.rect((x + 10.0, *box_y, 70.0, 24.0), 4.0, "lf-c1");
                svg.text(
                    (x + 45.0, box_y + 16.0),
                    "lf-mid lf-small lf-mono",
                    &format!("cuda:{i}"),
                );
                let to = if job == 0 { 116.0 } else { 168.0 };
                let from_y = if job == 0 { *edge_y } else { *box_y };
                svg.arrow(
                    (x + 45.0, from_y),
                    (dev_x(*d) + 45.0, to),
                    "lf-line lf-thin",
                );
            }
        }
        svg.text(
            (392.0, 208.0),
            "lf-end lf-small lf-muted",
            &format!("CUDA_DEVICE_ORDER {}", ORDERS[self.order]),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<String> = (0..VALUES.len()).map(Self::shown).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        vec![
            pick("order", "CUDA_DEVICE_ORDER", &ORDERS, self.order),
            pick("a", "Job A sees", &names, self.jobs[0]),
            pick("b", "Job B sees", &names, self.jobs[1]),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("order") {
            self.order = o.min(1);
        }
        for (job, id) in ["a", "b"].iter().enumerate() {
            if let Some(v) = action.picked(id) {
                self.jobs[job] = v.min(VALUES.len() - 1);
            }
        }
    }

    fn readout(&self) -> String {
        let shared = self.shared();
        let end = if shared.is_empty() {
            "they share no device".to_owned()
        } else {
            let list: Vec<String> = shared.iter().map(|d| format!("GPU {d}")).collect();
            format!("both use {}", list.join(" and "))
        };
        format!("{}; {}; {}.", self.sentence(0), self.sentence(1), end)
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "a" => is(want, self.seen(0).len() as f64),
            "b" => is(want, self.seen(1).len() as f64),
            "collide" => flag(want, !self.shared().is_empty()),
            "a0" => self.seen(0).first().is_some_and(|&d| is(want, d as f64)),
            "aset" => flag(want, VALUES[self.jobs[0]].is_some()),
            "order" => want == ORDERS[self.order],
            _ => false,
        })
    }
}

// Four processes on a node of two NUMA nodes.

/// The NUMA node each GPU hangs off.
const GPU_NODE: [usize; 4] = [0, 0, 1, 1];

/// The matrix's entry between two GPUs.
fn path(a: usize, b: usize) -> &'static str {
    if a == b {
        "same GPU"
    } else if GPU_NODE[a] == GPU_NODE[b] {
        "PIX"
    } else {
        "SYS"
    }
}

/// Four processes, their GPUs and the NUMA node of their threads.
#[derive(Clone, Debug)]
pub struct Topo {
    gpu: [usize; 4],
    node: [usize; 4],
    sel: usize,
}

impl Topo {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            gpu: [0, 1, 2, 3],
            node: [0; 4],
            sel: stop(spec.number("proc", 0.0), 0, 3) as usize,
        }
    }

    fn local(&self) -> usize {
        (0..4)
            .filter(|&p| GPU_NODE[self.gpu[p]] == self.node[p])
            .count()
    }

    fn shared(&self) -> usize {
        (0..4)
            .filter(|&p| (0..4).any(|q| q != p && self.gpu[q] == self.gpu[p]))
            .count()
    }

    fn exchanges(&self) -> [&'static str; 3] {
        [0, 1, 2].map(|p| path(self.gpu[p], self.gpu[p + 1]))
    }

    fn sys(&self) -> usize {
        self.exchanges().iter().filter(|e| **e == "SYS").count()
    }
}

impl Figure for Topo {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for n in 0..2 {
            let x = 8.0 + n as f64 * 200.0;
            svg.rect((x, 8.0, 184.0, 70.0), 6.0, "lf-c3");
            svg.text(
                (x + 92.0, 26.0),
                "lf-mid lf-bold",
                &format!("NUMA node {n}"),
            );
            svg.text(
                (x + 92.0, 44.0),
                "lf-mid lf-small",
                if n == 0 {
                    "cores 0–31"
                } else {
                    "cores 32–63"
                },
            );
            let here: Vec<String> = (0..4)
                .filter(|&p| self.node[p] == n)
                .map(|p| format!("P{p}"))
                .collect();
            svg.text(
                (x + 92.0, 66.0),
                "lf-mid lf-small lf-mono",
                &if here.is_empty() {
                    "no threads".to_owned()
                } else {
                    format!("threads: {}", here.join(" "))
                },
            );
            svg.line((x + 92.0, 78.0), (x + 92.0, 100.0), "lf-line");
            svg.rect((x + 42.0, 100.0, 100.0, 24.0), 4.0, "lf-box");
            svg.text((x + 92.0, 116.0), "lf-mid lf-small", "PCIe switch");
            for k in 0..2 {
                let g = n * 2 + k;
                let gx = x + k as f64 * 96.0;
                svg.line((x + 92.0, 124.0), (gx + 44.0, 146.0), "lf-line");
                let busy: Vec<String> = (0..4)
                    .filter(|&p| self.gpu[p] == g)
                    .map(|p| format!("P{p}"))
                    .collect();
                let class = if busy.len() > 1 {
                    "lf-fill-bad"
                } else {
                    "lf-c2"
                };
                svg.rect((gx, 146.0, 88.0, 44.0), 6.0, class);
                svg.text((gx + 44.0, 164.0), "lf-mid lf-bold", &format!("GPU {g}"));
                svg.text(
                    (gx + 44.0, 182.0),
                    "lf-mid lf-small lf-mono",
                    &if busy.is_empty() {
                        "idle".to_owned()
                    } else {
                        busy.join(" ")
                    },
                );
            }
        }
        svg.line((192.0, 43.0), (208.0, 43.0), "lf-line");
        svg.text((200.0, 92.0), "lf-mid lf-tiny lf-muted", "socket link");
        for p in 0..4 {
            let y = 214.0 + p as f64 * 20.0;
            let local = GPU_NODE[self.gpu[p]] == self.node[p];
            let class = if p == self.sel {
                "lf-small lf-bold"
            } else {
                "lf-small"
            };
            svg.text(
                (8.0, y),
                class,
                &format!(
                    "P{p}: GPU {}, threads on node {}",
                    self.gpu[p], self.node[p]
                ),
            );
            svg.text(
                (392.0, y),
                if local {
                    "lf-end lf-small lf-good"
                } else {
                    "lf-end lf-small lf-bad"
                },
                if local {
                    "copies local"
                } else {
                    "copies cross sockets"
                },
            );
        }
        let ex = self.exchanges();
        svg.text(
            (8.0, 310.0),
            "lf-small",
            &format!(
                "exchanges: P0–P1 {}, P1–P2 {}, P2–P3 {}",
                ex[0], ex[1], ex[2]
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("proc", "Process", &["P0", "P1", "P2", "P3"], self.sel),
            pick(
                "gpu",
                "Its GPU",
                &["GPU 0", "GPU 1", "GPU 2", "GPU 3"],
                self.gpu[self.sel],
            ),
            pick(
                "node",
                "Its threads",
                &["NUMA node 0", "NUMA node 1"],
                self.node[self.sel],
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(p) = action.picked("proc") {
            self.sel = p.min(3);
        }
        if let Some(g) = action.picked("gpu") {
            self.gpu[self.sel] = g.min(3);
        }
        if let Some(n) = action.picked("node") {
            self.node[self.sel] = n.min(1);
        }
    }

    fn readout(&self) -> String {
        let ex = self.exchanges();
        format!(
            "{} of 4 processes run on their GPU's NUMA node, {} a GPU with another process; the neighbour exchanges go P0 to P1 {}, P1 to P2 {} and P2 to P3 {}, {} crossing between sockets.",
            self.local(),
            if self.shared() == 0 {
                "none shares".to_owned()
            } else {
                format!("{} share", self.shared())
            },
            ex[0],
            ex[1],
            ex[2],
            self.sys(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "local" => is(want, self.local() as f64),
            "shared" => is(want, self.shared() as f64),
            "sys" => is(want, self.sys() as f64),
            _ => false,
        })
    }
}

// A plate split over two GPUs.

/// The links: name, GB/s, and whether the copy goes through the host.
const LINKS: [(&str, f64, bool); 4] = [
    ("host, laptopone's 6.68 GB/s", 6.68, true),
    ("host, PCIe 4.0 ×16", 31.5, true),
    ("peer, PCIe 4.0 ×16", 31.5, false),
    ("peer, NVLink 150 GB/s", 150.0, false),
];
/// A GPU's memory bandwidth in the model, GB/s: slow.rs's bound for laptopone.
const GPU_BW: f64 = 192.0;
/// The fixed costs, µs: a step's launch, and a copy.
const LAUNCH_US: f64 = 10.0;
const ALPHA_US: f64 = 10.0;

/// The plate and how it is split.
#[derive(Clone, Debug)]
pub struct Split {
    n: u32,
    link: usize,
    overlap: bool,
}

impl Split {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            n: Self::snap(spec.number("n", 512.0)),
            link: stop(spec.number("link", 0.0), 0, 3) as usize,
            overlap: spec.flag("overlap"),
        }
    }

    fn snap(n: f64) -> u32 {
        (stop(n, 128, 8192) / 128).max(1) * 128
    }

    /// One GPU's step, µs.
    fn one(n: f64) -> f64 {
        LAUNCH_US + n * n * 8.0 / (GPU_BW * 1e3)
    }

    /// The exchange of a step on `link`, µs.
    fn exchange(n: f64, link: usize) -> f64 {
        let (_, rate, host) = LINKS[link];
        let copy = ALPHA_US + n * 4.0 / (rate * 1e3);
        if host { 2.0 * copy } else { copy }
    }

    /// Two GPUs' step, µs: the half update and the exchange.
    fn two(n: f64, link: usize, overlap: bool) -> f64 {
        let half = n * n * 8.0 / 2.0 / (GPU_BW * 1e3);
        let ex = Self::exchange(n, link);
        LAUNCH_US + if overlap { half.max(ex) } else { half + ex }
    }

    pub fn speedup(&self) -> f64 {
        let n = f64::from(self.n);
        Self::one(n) / Self::two(n, self.link, self.overlap)
    }

    fn wins_at(&self, n: u32) -> bool {
        let n = f64::from(n);
        Self::two(n, self.link, self.overlap) < Self::one(n)
    }

    /// The smallest plate on the slider's steps where two GPUs win.
    pub fn smallest_win(&self) -> Option<u32> {
        (1..=64).map(|k| k * 128).find(|&n| self.wins_at(n))
    }

    /// Where two GPUs break even on `link` without overlap: half the update
    /// equals the exchange.
    pub fn break_even(link: usize) -> f64 {
        let (_, rate, host) = LINKS[link];
        let copies = if host { 2.0 } else { 1.0 };
        let a = 4.0 / (GPU_BW * 1e3);
        let b = copies * 4.0 / (rate * 1e3);
        let c = copies * ALPHA_US;
        (b + (b * b + 4.0 * a * c).sqrt()) / (2.0 * a)
    }
}

/// A time in µs, as it reads best.
fn us(t: f64) -> String {
    if t >= 1000.0 {
        format!("{} ms", tidy(t / 1000.0, 2))
    } else {
        format!("{} µs", tidy(t, 1))
    }
}

impl Figure for Split {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let n = f64::from(self.n);
        let (_, rate, host) = LINKS[self.link];
        svg.rect((8.0, 14.0, 90.0, 40.0), 6.0, "lf-c2");
        svg.text((53.0, 39.0), "lf-mid lf-bold", "GPU 0");
        svg.rect((302.0, 14.0, 90.0, 40.0), 6.0, "lf-c2");
        svg.text((347.0, 39.0), "lf-mid lf-bold", "GPU 1");
        if host {
            svg.rect((160.0, 14.0, 80.0, 40.0), 6.0, "lf-c3");
            svg.text((200.0, 39.0), "lf-mid", "host");
            svg.line((98.0, 34.0), (160.0, 34.0), "lf-line");
            svg.line((240.0, 34.0), (302.0, 34.0), "lf-line");
        } else {
            svg.line((98.0, 34.0), (302.0, 34.0), "lf-accent-line");
            svg.text((200.0, 28.0), "lf-mid lf-small", "direct");
        }
        let row = n * 4.0;
        svg.text(
            (200.0, 76.0),
            "lf-mid lf-small",
            &format!(
                "{} bytes cross a step, {} on the links, at {} GB/s",
                grouped((2.0 * row) as u128),
                grouped((if host { 4.0 } else { 2.0 } * row) as u128),
                tidy(rate, 2)
            ),
        );
        let t1 = Self::one(n);
        let t2 = Self::two(n, self.link, self.overlap);
        let half = n * n * 8.0 / 2.0 / (GPU_BW * 1e3);
        let ex = Self::exchange(n, self.link);
        let scale = 280.0 / t1.max(t2);
        let x0 = 104.0;
        svg.text((8.0, 120.0), "lf-small lf-bold", "one GPU");
        svg.rect((x0, 106.0, (t1 * scale).max(1.0), 22.0), 0.0, "lf-c1");
        svg.text((8.0, 136.0), "lf-small lf-muted", &us(t1));
        svg.text((8.0, 176.0), "lf-small lf-bold", "two GPUs");
        let launch = LAUNCH_US * scale;
        let work = half * scale;
        svg.rect((x0, 162.0, (launch + work).max(1.0), 22.0), 0.0, "lf-c1");
        if self.overlap {
            svg.rect(
                (x0 + launch, 188.0, (ex * scale).max(1.0), 10.0),
                0.0,
                "lf-c4",
            );
        } else {
            svg.rect(
                (x0 + launch + work, 162.0, (ex * scale).max(1.0), 22.0),
                0.0,
                "lf-c4",
            );
        }
        svg.text((8.0, 192.0), "lf-small lf-muted", &us(t2));
        for (x, class, name) in [(8.0, "lf-c1", "update"), (110.0, "lf-c4", "exchange")] {
            svg.rect((x, 216.0, 12.0, 12.0), 2.0, class);
            svg.text((x + 18.0, 227.0), "lf-small", name);
        }
        svg.text(
            (392.0, 227.0),
            "lf-end lf-small lf-muted",
            &format!("exchange {}", us(ex)),
        );
        let s = self.speedup();
        svg.text(
            (200.0, 268.0),
            if s > 1.0 {
                "lf-mid lf-bold lf-good"
            } else {
                "lf-mid lf-bold lf-bad"
            },
            &format!(
                "N = {}: two GPUs {} ({}×)",
                grouped(u128::from(self.n)),
                if s > 1.0 { "win" } else { "lose" },
                tidy(s, 2)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "n",
                "Plate side N",
                (128.0, 8192.0, 128.0),
                f64::from(self.n),
                grouped(u128::from(self.n)),
            ),
            pick("link", "Path", &LINKS.map(|l| l.0), self.link),
            toggle("overlap", "Overlap the exchange", self.overlap),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("n") {
            self.n = Self::snap(v);
        }
        if let Some(l) = action.picked("link") {
            self.link = l.min(3);
        }
        if action.pressed() == Some("overlap") {
            self.overlap = !self.overlap;
        }
    }

    fn readout(&self) -> String {
        let n = f64::from(self.n);
        format!(
            "On a {} × {} plate, {}{}, one GPU takes {} a step and two take {}, of which the exchange is {}: two GPUs are {} times as fast.",
            grouped(u128::from(self.n)),
            grouped(u128::from(self.n)),
            LINKS[self.link].0,
            if self.overlap { ", overlapped" } else { "" },
            us(Self::one(n)),
            us(Self::two(n, self.link, self.overlap)),
            us(Self::exchange(n, self.link)),
            tidy(self.speedup(), 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "n" => is(want, f64::from(self.n)),
            "link" => is(want, self.link as f64),
            "overlap" => flag(want, self.overlap),
            "win" => flag(want, self.wins_at(self.n)),
            "edge" => flag(
                want,
                self.wins_at(self.n) && (self.n == 128 || !self.wins_at(self.n - 128)),
            ),
            _ => false,
        })
    }
}

// One GPU shared by three jobs.

const MODES: [&str; 3] = ["time slicing", "MPS", "MIG"];
const EVENTS: [&str; 3] = ["nothing", "B grows 20 GB", "B faults"];
/// The jobs: name, what it is, GB held, and its MIG instance (name, GB).
const JOBS: [(&str, &str, f64, &str, f64); 3] = [
    ("A", "inference", 4.0, "2g.10gb", 10.0),
    ("B", "training", 18.0, "3g.20gb", 20.0),
    ("C", "notebook", 3.0, "1g.5gb", 5.0),
];
/// The GPU's memory, GB, and how much B asks for more.
const GPU_GB: f64 = 40.0;
const GROW_GB: f64 = 20.0;

/// Three jobs on one A100 40GB.
#[derive(Clone, Debug)]
pub struct Share {
    mode: usize,
    event: usize,
}

/// What became of a job.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fate {
    Running,
    OutOfMemory,
    Killed,
    /// Hit by the fault of another client.
    Error,
    /// Running, but promised no isolation.
    Exposed,
}

impl Share {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            mode: stop(spec.number("mode", 0.0), 0, 2) as usize,
            event: stop(spec.number("event", 0.0), 0, 2) as usize,
        }
    }

    fn free(&self) -> f64 {
        GPU_GB - JOBS.iter().map(|j| j.2).sum::<f64>()
    }

    fn fate(&self, job: usize) -> Fate {
        match (self.event, job == 1, self.mode) {
            (0, _, _) => Fate::Running,
            (1, true, 2) => Fate::OutOfMemory,
            (1, true, _) => {
                if GROW_GB > self.free() {
                    Fate::OutOfMemory
                } else {
                    Fate::Running
                }
            }
            (1, false, 2) => Fate::Running,
            (1, false, _) => Fate::Exposed,
            (2, true, _) => Fate::Killed,
            (2, false, 0) => Fate::Exposed,
            (2, false, 1) => Fate::Error,
            _ => Fate::Running,
        }
    }

    fn others_ok(&self) -> bool {
        self.fate(0) == Fate::Running && self.fate(2) == Fate::Running
    }

    fn memory(&self, job: usize) -> String {
        if self.mode == 2 {
            format!("its {} GB", tidy(JOBS[job].4, 0))
        } else {
            format!("any of {} GB free", tidy(self.free(), 0))
        }
    }

    fn compute(&self) -> &'static str {
        ["SMs in turns", "kernels at once", "its own SMs"][self.mode]
    }

    fn fate_text(&self, job: usize) -> String {
        match self.fate(job) {
            Fate::Running => "running".to_owned(),
            Fate::OutOfMemory => "out of memory".to_owned(),
            Fate::Killed => "ended by its fault".to_owned(),
            Fate::Error => "hit by B's fault".to_owned(),
            Fate::Exposed => (if self.event == 1 {
                "running, nothing reserved"
            } else {
                "not isolated"
            })
            .to_owned(),
        }
    }
}

impl Figure for Share {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 18.0),
            "lf-small lf-bold",
            &format!("A100 40GB, {}", MODES[self.mode]),
        );
        if self.mode == 2 {
            let mut x = 8.0;
            for (name, gb, owner) in [
                ("2g.10gb", 10.0, "A"),
                ("3g.20gb", 20.0, "B"),
                ("1g.5gb", 5.0, "C"),
                ("1g.5gb", 5.0, "free"),
            ] {
                let w = 384.0 * gb / GPU_GB;
                svg.rect(
                    (x, 28.0, w - 4.0, 52.0),
                    4.0,
                    if owner == "free" { "lf-box" } else { "lf-c2" },
                );
                svg.text((x + w / 2.0 - 2.0, 50.0), "lf-mid lf-small lf-mono", name);
                svg.text((x + w / 2.0 - 2.0, 68.0), "lf-mid lf-small", owner);
                x += w;
            }
        } else {
            svg.rect((8.0, 28.0, 384.0, 52.0), 4.0, "lf-c2");
            svg.text(
                (200.0, 50.0),
                "lf-mid lf-small",
                &format!("one device, {} GB, shared by A, B and C", tidy(GPU_GB, 0)),
            );
            svg.text(
                (200.0, 68.0),
                "lf-mid lf-small lf-muted",
                if self.mode == 0 {
                    "one context at a time"
                } else {
                    "one MPS server for all clients"
                },
            );
        }
        svg.text((8.0, 104.0), "lf-small lf-muted", "job");
        svg.text((120.0, 104.0), "lf-small lf-muted", "memory it may use");
        svg.text(
            (392.0, 104.0),
            "lf-end lf-small lf-muted",
            "after the event",
        );
        for (j, (name, what, gb, _, _)) in JOBS.iter().enumerate() {
            let y = 132.0 + j as f64 * 44.0;
            svg.rect((8.0, y - 18.0, 384.0, 36.0), 4.0, "lf-soft");
            svg.text(
                (14.0, y - 2.0),
                "lf-small lf-bold",
                &format!("{name}: {what}"),
            );
            svg.text(
                (14.0, y + 12.0),
                "lf-small",
                &format!("holds {} GB", tidy(*gb, 0)),
            );
            svg.text((120.0, y - 2.0), "lf-small", &self.memory(j));
            svg.text((120.0, y + 12.0), "lf-small lf-muted", self.compute());
            let class = match self.fate(j) {
                Fate::Running => "lf-end lf-small lf-good",
                Fate::Exposed => "lf-end lf-small lf-warn",
                _ => "lf-end lf-small lf-bad",
            };
            svg.text((386.0, y + 5.0), class, &self.fate_text(j));
        }
        svg.text(
            (8.0, 286.0),
            "lf-small",
            &format!("event: {}", EVENTS[self.event]),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("mode", "Sharing", &MODES, self.mode),
            pick("event", "What B does", &EVENTS, self.event),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(m) = action.picked("mode") {
            self.mode = m.min(2);
        }
        if let Some(e) = action.picked("event") {
            self.event = e.min(2);
        }
    }

    fn readout(&self) -> String {
        format!(
            "Under {}, with {} by B: A is {}, B is {}, C is {}; A may use {}, B {}, C {}.",
            MODES[self.mode],
            match self.event {
                0 => "no event",
                1 => "a request for 20 GB more",
                _ => "a fatal fault",
            },
            self.fate_text(0),
            self.fate_text(1),
            self.fate_text(2),
            self.memory(0),
            self.memory(1),
            self.memory(2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "mode" => want == ["slicing", "mps", "mig"][self.mode],
            "event" => want == ["none", "grow", "fault"][self.event],
            "others" => want == if self.others_ok() { "ok" } else { "hit" },
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    #[test]
    fn the_lesson_holds_together() {
        let lesson = multi();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let figures = steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three texts in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(steps.get(i + 1), Some(Step::Question(_))), "{i}");
            }
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("mgpu-"), "{}", spec.id);
                let f = figure(spec).unwrap();
                let (w, h) = f.size();
                assert!(w <= 400 && h <= 340, "{}", spec.id);
                assert!(f.controls().len() <= 4, "{}", spec.id);
                assert!(f.readout().ends_with('.'), "{}", spec.id);
            }
        }
        let number = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .and_then(|q| match q.answer {
                    Answer::Number { value, .. } => Some(value),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(number(".count"), 2.0);
        assert_eq!(number(".sweep"), 4.0);
        assert_eq!(number(".halobytes"), 65_536.0);
        assert_eq!(number(".unused"), 10.0);
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains('—'), "an em dash");
        assert!(!all.contains("{MULTI") && !all.contains("NaN") && !all.contains("inf "));
        assert!(!all.contains("bobby") && !all.contains("100.69") && !all.contains("/home/"));
        assert!(all.contains("Next: the lab, A kernel, a profile, a repair"));
        // The numbers the text states.
        assert!(all.contains("68.2 ms") && all.contains("7.16 ms"), "paths");
        assert!(all.contains("≈ 0.17 ms a step"), "ring");
        assert!(all.contains("2× with one block") || all.contains("1.97×"));
    }

    #[test]
    fn the_shown_runs_follow_the_rules() {
        // laptopone's runs, by the guide's rule on one device.
        let one = |v: &str| {
            let mut seen = Vec::new();
            for item in v.split(',').filter(|s| !s.is_empty()) {
                match item.parse::<usize>() {
                    Ok(i) if i < 1 => seen.push(i),
                    _ => break,
                }
            }
            seen.len()
        };
        assert_eq!(one("0"), 1);
        assert_eq!(one("1"), 0);
        assert_eq!(one("0,1"), 1);
        assert_eq!(one("1,0"), 0);
        assert!(
            ENUM_RUN.contains("CUDA_VISIBLE_DEVICES=1,0\ncudaGetDeviceCount: cudaErrorNoDevice")
        );
        // The medians.
        assert!((ONE_BLOCK.1 / ONE_BLOCK.0 - 1.97).abs() < 0.01);
        assert!((FULL_GPU.1 / FULL_GPU.0 - 2.08).abs() < 0.01);
        assert!((FULL_GPU.2 / FULL_GPU.0 - 1.88).abs() < 0.01);
        assert!(MEM_RUN.contains("596 MiB") && CTX_RUN.contains("84 MiB"));
        assert!(PLATE_RUN.contains("differing from the whole plate: 0"));
    }

    #[test]
    fn visible_maps_indices_by_the_guide() {
        assert_eq!(visible(None, false), vec![0, 1, 2, 3]);
        assert_eq!(visible(None, true), vec![3, 0, 1, 2]);
        assert_eq!(visible(Some(""), true), Vec::<usize>::new());
        assert_eq!(visible(Some("2,0,5,1"), true), vec![2, 0]);
        assert_eq!(visible(Some("3,2"), false), vec![3, 2]);
        let mut f = Visible::new(&fig("mgpu-visible"));
        assert!(!f.reached("a=2&b=2&collide=0"));
        assert!(f.reached("collide=1&a=4"));
        // Unset, default order: cuda:0 is the fourth device.
        assert!(f.reached("a0=3&aset=0"));
        f.act(&choose("order", 1));
        assert!(f.reached("a0=0"));
        f.act(&choose("a", 4));
        f.act(&choose("b", 5));
        assert!(f.reached("a=2&b=2&collide=0"));
        assert!(f.readout().contains("they share no device"));
        f.act(&choose("b", 8));
        assert!(f.reached("b=2&collide=1"));
        let drawn = f.draw();
        assert!(drawn.contains("cuda:1") && drawn.contains("A and B"));
        assert!(drawn.contains("PCI_BUS_ID"));
    }

    #[test]
    fn topo_counts_local_shared_and_crossings() {
        let mut f = Topo::new(&fig("mgpu-topo"));
        assert_eq!((f.local(), f.shared(), f.sys()), (2, 0, 1));
        assert!(!f.reached("local=4&shared=0&sys=1"));
        f.act(&choose("proc", 2));
        f.act(&choose("node", 1));
        f.act(&choose("proc", 3));
        f.act(&choose("node", 1));
        assert!(f.reached("local=4&shared=0&sys=1"));
        // Swapping P1's and P2's GPUs makes every exchange cross.
        f.act(&choose("proc", 1));
        f.act(&choose("gpu", 2));
        f.act(&choose("node", 1));
        f.act(&choose("proc", 2));
        f.act(&choose("gpu", 1));
        f.act(&choose("node", 0));
        assert_eq!((f.local(), f.sys()), (4, 3));
        f.act(&choose("gpu", 2));
        assert_eq!(f.shared(), 2);
        let drawn = f.draw();
        assert!(drawn.contains("NUMA node 1") && drawn.contains("P1 P2"));
        assert!(f.readout().contains("2 share"));
    }

    #[test]
    fn split_models_the_step() {
        // The break-even through the host, and the slider's first win.
        let even = Split::break_even(0);
        assert!((even - 1009.0).abs() < 2.0, "{even}");
        let f = Split::new(&fig("mgpu-split"));
        assert_eq!(f.smallest_win(), Some(1024));
        let o = Split::new(&fig("mgpu-split").set("overlap", 1));
        let ov = o.smallest_win().unwrap();
        assert!(ov < 1024, "{ov}");
        // Exchange through the host: two copies of (10 µs + a row's bytes).
        let ex = Split::exchange(1024.0, 0);
        assert!((ex - 2.0 * (10.0 + 4096.0 / 6680.0)).abs() < 1e-9);
        let big = Split::new(&fig("mgpu-split").set("n", 8192));
        assert!(big.speedup() > 1.9 && big.speedup() < 2.0);
        // The goal, by the slider.
        let mut f = Split::new(&fig("mgpu-split"));
        assert!(!f.reached("link=0&overlap=0&edge=1"));
        f.act(&Action::Set("n".into(), 1024.0));
        assert!(f.reached("link=0&overlap=0&edge=1"));
        f.act(&Action::Set("n".into(), 1152.0));
        assert!(f.reached("win=1&edge=0"));
        f.act(&choose("link", 3));
        f.act(&Action::Press("overlap".into()));
        assert!(f.reached("link=3&overlap=1&win=1"));
        assert!(f.draw().contains("direct"));
        // The paths of the text.
        let gib: f64 = 1_073_741_824.0;
        assert!((2.0 * gib / 31.5e9 * 1e3 - 68.17).abs() < 0.01);
        assert!((gib / 150e9 * 1e3 - 7.158).abs() < 0.001);
    }

    #[test]
    fn share_follows_the_documented_rules() {
        let mut f = Share::new(&fig("mgpu-share"));
        assert!(!f.reached("event=fault&others=ok"));
        assert!(f.reached("others=ok"));
        f.act(&choose("event", 2));
        assert!(f.reached("event=fault&others=hit"));
        f.act(&choose("mode", 1));
        assert_eq!(f.fate(0), Fate::Error);
        f.act(&choose("mode", 2));
        assert!(f.reached("event=fault&others=ok&mode=mig"));
        // B grows by 20 GB: 15 GB free when shared, 2 GB left in its instance.
        f.act(&choose("event", 1));
        assert_eq!(f.fate(1), Fate::OutOfMemory);
        assert!(f.others_ok());
        f.act(&choose("mode", 0));
        assert!((f.free() - 15.0).abs() < 1e-9);
        assert_eq!(f.fate(1), Fate::OutOfMemory);
        assert_eq!(f.fate(0), Fate::Exposed);
        assert!(f.draw().contains("any of 15 GB free"));
        f.act(&choose("mode", 2));
        assert!(f.draw().contains("3g.20gb"));
        // The MIG instances fit the A100 40GB: eighths of memory.
        let used: f64 = JOBS.iter().map(|j| j.4).sum::<f64>() + 5.0;
        assert!((used - GPU_GB).abs() < 1e-9);
    }
}
