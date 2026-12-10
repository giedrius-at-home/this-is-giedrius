//! Lesson 4: host and device, transfers and pinned memory.
//!
//! Its figures: one copy of 8 MiB from pageable or pinned memory, with
//! `cudaMemcpy` or `cudaMemcpyAsync`, tick by tick through the staging
//! buffer and the DMA engine, with what the host thread does meanwhile; two
//! batches of copy in, kernel and copy out on one stream, two streams or
//! the legacy default stream, by the stream rules; one training step of
//! PyTorch lines with a naive timer against the GPU's work; and a step's
//! budget of copies, kernels and round trips against the link.
//!
//! Sources, all read on 10 December 2026: NVIDIA's CUDA C++ Best Practices
//! Guide v13.2 (sections 9.1.1, 10.1, 10.1.1, 10.1.2, 10.1.3, 10.1.4), the
//! CUDA Programming Guide v13.2 (2.3.2 to 2.3.2.4, 2.3.3.3, 2.3.6.1,
//! 2.3.6.2, 2.4.2.2, 2.4.2.4, 2.4.3, 2.4.3.1), the CUDA Runtime API v13.2
//! ("API synchronization behavior"; `cudaMallocHost`, `cudaHostAlloc`,
//! `cudaHostRegister`, `cudaFreeHost`, `cudaMemcpy`, `cudaMemcpyAsync`;
//! `cudaStreamCreate`, `cudaStreamSynchronize`, `cudaStreamQuery`), the
//! GPUDirect Storage Overview Guide v1.20; PyTorch 2.15: the "CUDA
//! semantics" note, the `torch.Tensor.to` page, the `torch.utils.data` page
//! (memory pinning), and `aten/src/ATen/native/cuda/Copy.cu` at tag
//! v2.15.0; Linux 7.0's `drivers/pci/pci.h` (`PCIE_SPEED2MBS_ENC`); the
//! mlock(2) page of Linux man-pages 6.19.
//!
//! Run for the lesson on laptopone (RTX 3050 Ti Laptop GPU, driver
//! 595.112.07, CUDA 13.2, PyTorch 2.15.0+cu132): the link read from
//! `nvidia-smi` and sysfs, `xfer.cu`, and five PyTorch scripts. Run on the
//! server: `lock.c`.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![transfers()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "xfer-path" => Box::new(Path::new(spec)),
        "xfer-streams" => Box::new(Streams::new(spec)),
        "xfer-sync" => Box::new(Timer::new(spec)),
        "xfer-budget" => Box::new(Budget::new(spec)),
        _ => return None,
    })
}

// What was run, and what it printed.

/// On laptopone: the link, as `nvidia-smi` reports it.
const LINK_CMD: &str = r#"nvidia-smi --query-gpu=name,temperature.gpu,pcie.link.gen.current,pcie.link.gen.max,pcie.link.width.current,pcie.link.width.max --format=csv
nvidia-smi -q | grep -A14 "GPU Link Info""#;

const LINK_RUN: &str = "name, temperature.gpu, pcie.link.gen.current, pcie.link.gen.max, pcie.link.width.current, pcie.link.width.max
NVIDIA GeForce RTX 3050 Ti Laptop GPU, 36, 3, 3, 8, 16
        GPU Link Info
            PCIe Generation
                Max                                    : 3
                Current                                : 3
                Device Current                         : 3
                Device Max                             : 4
                Host Max                               : 3
            Link Width
                Max                                    : 16x
                Current                                : 8x";

/// On laptopone: the same link from sysfs, with the GPU idle.
const SYSFS_CMD: &str = r#"p=$(readlink -f /sys/bus/pci/devices/0000:01:00.0/..); echo $p
for f in current_link_speed current_link_width max_link_speed max_link_width; do echo "$f: $(cat $p/$f)"; done
for f in current_link_speed current_link_width max_link_speed max_link_width; do echo "gpu $f: $(cat /sys/bus/pci/devices/0000:01:00.0/$f)"; done"#;

const SYSFS_RUN: &str = "/sys/devices/pci0000:00/0000:00:01.1
current_link_speed: 2.5 GT/s PCIe
current_link_width: 8
max_link_speed: 8.0 GT/s PCIe
max_link_width: 8
gpu current_link_speed: 2.5 GT/s PCIe
gpu current_link_width: 8
gpu max_link_speed: 16.0 GT/s PCIe
gpu max_link_width: 16";

/// On the server: `mlock` and `VmLck`, built with gcc 15.2 `-O2`.
const LOCK_C: &str = r#"// Lock 4 MiB of this process's memory into RAM and read what the kernel says.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>

static void show(const char *when)
{
    FILE *f = fopen("/proc/self/status", "r");
    char line[256];
    while (fgets(line, sizeof line, f))
        if (strncmp(line, "VmLck", 5) == 0 || strncmp(line, "VmRSS", 5) == 0)
            printf("%-14s %s", when, line);
    fclose(f);
}

int main(void)
{
    setvbuf(stdout, NULL, _IONBF, 0);
    size_t bytes = 4 << 20;
    char *buf = malloc(bytes);
    show("after malloc:");
    if (mlock(buf, bytes) != 0) { perror("mlock"); return 1; }
    show("after mlock:");
    munlock(buf, bytes);
    show("after munlock:");
    char *big = malloc(64 << 20);
    if (mlock(big, 64 << 20) != 0) perror("mlock of 64 MiB");
    free(big);
    free(buf);
    return 0;
}"#;

const LOCK_RUN: &str = "after malloc:  VmLck:	       0 kB
after malloc:  VmRSS:	    1076 kB
after mlock:   VmLck:	    4100 kB
after mlock:   VmRSS:	    5364 kB
after munlock: VmLck:	       0 kB
after munlock: VmRSS:	    5364 kB
mlock of 64 MiB: Cannot allocate memory";

/// On laptopone: pinning 256 MiB from PyTorch, and what `/proc` says.
const PINLCK_PY: &str = r#"import resource
import torch

def status():
    with open("/proc/self/status") as f:
        return [l.split()[:3] for l in f if l.startswith(("VmLck", "VmPin"))]

torch.ones(1, device="cuda")
print("RLIMIT_MEMLOCK (soft, bytes):", resource.getrlimit(resource.RLIMIT_MEMLOCK)[0])
print("before:", status())
x = torch.ones(256 * 2**20, dtype=torch.uint8).pin_memory()
print("256 MiB pinned:", x.is_pinned(), status())"#;

const PINLCK_RUN: &str = "RLIMIT_MEMLOCK (soft, bytes): 8388608
before: [['VmLck:', '0', 'kB'], ['VmPin:', '0', 'kB']]
256 MiB pinned: True [['VmLck:', '0', 'kB'], ['VmPin:', '0', 'kB']]";

/// On laptopone: the C++ program, built with nvcc 13.2 `-O2 -arch=sm_86`.
const XFER_CU: &str = r#"// Pageable against pinned copies, and two streams overlapping copies with a kernel.
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <algorithm>
#include <vector>

#define CHECK(call) do { cudaError_t e = (call); if (e != cudaSuccess) { \
    printf("%s failed: %s\n", #call, cudaGetErrorString(e)); return 1; } } while (0)

__global__ void work(float* x, int n, int rounds)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) {
        float v = x[i];
        for (int r = 0; r < rounds; ++r) v = v * 0.999f + 0.001f;
        x[i] = v;
    }
}

// The median time of seven copies, in ms, timed with events on stream 0.
float copy_ms(void* dst, const void* src, size_t bytes, cudaMemcpyKind kind)
{
    cudaEvent_t a, b;
    cudaEventCreate(&a); cudaEventCreate(&b);
    std::vector<float> ms;
    for (int r = 0; r < 7; ++r) {
        cudaEventRecord(a);
        cudaMemcpy(dst, src, bytes, kind);
        cudaEventRecord(b);
        cudaEventSynchronize(b);
        float t; cudaEventElapsedTime(&t, a, b);
        ms.push_back(t);
    }
    std::sort(ms.begin(), ms.end());
    return ms[3];
}

int main()
{
    const size_t bytes = size_t(64) << 20;             // 64 MiB
    float* d;
    CHECK(cudaMalloc((void**)&d, bytes));
    float* pageable = (float*)malloc(bytes);
    float* pinned;
    CHECK(cudaMallocHost((void**)&pinned, bytes));      // page-locked
    memset(pageable, 0, bytes); memset(pinned, 0, bytes);

    float t;
    t = copy_ms(d, pageable, bytes, cudaMemcpyHostToDevice);
    printf("host to device, pageable: %6.2f ms, %5.2f GB/s\n", t, bytes / t / 1e6);
    t = copy_ms(d, pinned, bytes, cudaMemcpyHostToDevice);
    printf("host to device, pinned:   %6.2f ms, %5.2f GB/s\n", t, bytes / t / 1e6);
    t = copy_ms(pageable, d, bytes, cudaMemcpyDeviceToHost);
    printf("device to host, pageable: %6.2f ms, %5.2f GB/s\n", t, bytes / t / 1e6);
    t = copy_ms(pinned, d, bytes, cudaMemcpyDeviceToHost);
    printf("device to host, pinned:   %6.2f ms, %5.2f GB/s\n", t, bytes / t / 1e6);

    // Two batches of 32 MiB: copy in, kernel, copy out; on one stream, then on two.
    const int n = int(bytes / sizeof(float) / 2);
    const int rounds = 400;
    cudaStream_t s[2];
    CHECK(cudaStreamCreate(&s[0])); CHECK(cudaStreamCreate(&s[1]));
    cudaEvent_t a, b;
    cudaEventCreate(&a); cudaEventCreate(&b);
    for (int streams = 1; streams <= 2; ++streams) {
        std::vector<float> ms;
        for (int r = 0; r < 7; ++r) {
            cudaEventRecord(a);
            for (int k = 0; k < 2; ++k) {
                cudaStream_t st = s[k % streams];
                float* h = pinned + size_t(k) * n;
                float* dk = d + size_t(k) * n;
                cudaMemcpyAsync(dk, h, n * sizeof(float), cudaMemcpyHostToDevice, st);
                work<<<(n + 255) / 256, 256, 0, st>>>(dk, n, rounds);
                cudaMemcpyAsync(h, dk, n * sizeof(float), cudaMemcpyDeviceToHost, st);
            }
            cudaEventRecord(b);                 // legacy default stream: waits for both
            cudaEventSynchronize(b);
            float x; cudaEventElapsedTime(&x, a, b);
            ms.push_back(x);
        }
        std::sort(ms.begin(), ms.end());
        printf("two batches on %d stream%s: %6.2f ms (min %.2f, max %.2f)\n",
               streams, streams == 1 ? " " : "s", ms[3], ms[0], ms[6]);
    }
    // One batch, each part alone, to see what overlapped.
    for (int part = 0; part < 3; ++part) {
        std::vector<float> ms;
        for (int r = 0; r < 7; ++r) {
            cudaEventRecord(a, s[0]);
            if (part == 0) cudaMemcpyAsync(d, pinned, n * sizeof(float), cudaMemcpyHostToDevice, s[0]);
            if (part == 1) work<<<(n + 255) / 256, 256, 0, s[0]>>>(d, n, rounds);
            if (part == 2) cudaMemcpyAsync(pinned, d, n * sizeof(float), cudaMemcpyDeviceToHost, s[0]);
            cudaEventRecord(b, s[0]);
            cudaEventSynchronize(b);
            float x; cudaEventElapsedTime(&x, a, b);
            ms.push_back(x);
        }
        std::sort(ms.begin(), ms.end());
        const char* names[3] = {"copy in ", "kernel  ", "copy out"};
        printf("one batch, %s alone: %6.2f ms\n", names[part], ms[3]);
    }
    CHECK(cudaGetLastError());
    int dev; cudaGetDevice(&dev);
    cudaDeviceProp p; cudaGetDeviceProperties(&p, dev);
    printf("%s: asyncEngineCount = %d\n", p.name, p.asyncEngineCount);
    cudaFreeHost(pinned); free(pageable); cudaFree(d);
    return 0;
}"#;

const XFER_RUN: &str = "host to device, pageable:  10.27 ms,  6.53 GB/s
host to device, pinned:    10.04 ms,  6.68 GB/s
device to host, pageable:  10.14 ms,  6.62 GB/s
device to host, pinned:     9.93 ms,  6.76 GB/s
two batches on 1 stream :  21.76 ms (min 21.74, max 21.80)
two batches on 2 streams:  16.44 ms (min 16.43, max 16.45)
one batch, copy in  alone:   5.02 ms
one batch, kernel   alone:   0.86 ms
one batch, copy out alone:   4.96 ms
NVIDIA GeForce RTX 3050 Ti Laptop GPU: asyncEngineCount = 2";

/// On laptopone: pageable against pinned from PyTorch.
const COPY_PY: &str = r#"import statistics, time
import torch

def med(xs):
    xs = sorted(xs)
    return statistics.median(xs), xs[0], xs[-1]

def h2d(src, reps=7):
    ts = []
    for _ in range(reps):
        torch.cuda.synchronize()
        t = time.perf_counter()
        d = src.to("cuda")
        torch.cuda.synchronize()
        ts.append(time.perf_counter() - t)
    return med(ts)

def d2h(dev, dst, reps=7):
    ts = []
    for _ in range(reps):
        torch.cuda.synchronize()
        t = time.perf_counter()
        dst.copy_(dev)
        torch.cuda.synchronize()
        ts.append(time.perf_counter() - t)
    return med(ts)

print(torch.__version__, torch.version.cuda, torch.cuda.get_device_name(0))
torch.ones(1, device="cuda")  # start CUDA before timing anything
print("host to device, GB/s (median of 7, min..max of the times)")
for mib in [1, 16, 256]:
    n = mib * 2**20
    pageable = torch.ones(n, dtype=torch.uint8)
    pinned = torch.ones(n, dtype=torch.uint8).pin_memory()
    for name, src in [("pageable", pageable), ("pinned", pinned)]:
        m, lo, hi = h2d(src)
        print(f"{mib:>4} MiB {name:>8}: {n / m / 1e9:5.2f} GB/s  ({m*1e3:7.3f} ms, {lo*1e3:.3f}..{hi*1e3:.3f})")
print("device to host, 256 MiB")
dev = torch.ones(256 * 2**20, dtype=torch.uint8, device="cuda")
for name, dst in [("pageable", torch.empty(256 * 2**20, dtype=torch.uint8)),
                  ("pinned", torch.empty(256 * 2**20, dtype=torch.uint8).pin_memory())]:
    m, lo, hi = d2h(dev, dst)
    print(f" 256 MiB {name:>8}: {256 * 2**20 / m / 1e9:5.2f} GB/s  ({m*1e3:7.3f} ms, {lo*1e3:.3f}..{hi*1e3:.3f})")"#;

const COPY_RUN: &str = "2.15.0+cu132 13.2 NVIDIA GeForce RTX 3050 Ti Laptop GPU
host to device, GB/s (median of 7, min..max of the times)
   1 MiB pageable:  4.78 GB/s  (  0.219 ms, 0.218..0.456)
   1 MiB   pinned:  5.77 GB/s  (  0.182 ms, 0.181..0.187)
  16 MiB pageable:  6.09 GB/s  (  2.754 ms, 2.739..3.073)
  16 MiB   pinned:  6.61 GB/s  (  2.539 ms, 2.530..2.577)
 256 MiB pageable:  6.57 GB/s  ( 40.835 ms, 40.794..41.245)
 256 MiB   pinned:  6.68 GB/s  ( 40.209 ms, 40.169..40.222)
device to host, 256 MiB
 256 MiB pageable:  6.68 GB/s  ( 40.214 ms, 40.180..131.135)
 256 MiB   pinned:  6.76 GB/s  ( 39.726 ms, 39.710..39.743)";

/// On laptopone: `non_blocking`, the timing trap, and small copies.
const NB_PY: &str = r#"import statistics, time
import torch

torch.ones(1, device="cuda")
n = 256 * 2**20
pageable = torch.ones(n, dtype=torch.uint8)
pinned = torch.ones(n, dtype=torch.uint8).pin_memory()
print("non_blocking=True, 256 MiB: time for .to() to return, then to finish (median of 7, ms)")
for name, src in [("pageable", pageable), ("pinned", pinned)]:
    ret, done = [], []
    for _ in range(7):
        torch.cuda.synchronize()
        t = time.perf_counter()
        d = src.to("cuda", non_blocking=True)
        t1 = time.perf_counter()
        torch.cuda.synchronize()
        t2 = time.perf_counter()
        ret.append((t1 - t) * 1e3); done.append((t2 - t) * 1e3)
    print(f"{name:>8}: returns after {statistics.median(ret):8.3f} ms, done after {statistics.median(done):8.3f} ms")

print("the timing trap: 20 matmuls of 2048 x 2048, float32")
a = torch.randn(2048, 2048, device="cuda")
for _ in range(3):
    b = a @ a
torch.cuda.synchronize()
for sync in [False, True]:
    t = time.perf_counter()
    for _ in range(20):
        b = a @ a
    t1 = time.perf_counter()
    if sync:
        torch.cuda.synchronize()
    t2 = time.perf_counter()
    v = b[0, 0].item()
    t3 = time.perf_counter()
    print(f"sync={sync}: loop {(t1-t)*1e3:8.2f} ms, synchronize {(t2-t1)*1e3:8.2f} ms, item() {(t3-t2)*1e3:8.2f} ms")

print("many small copies against one large one (pinned, 4 MiB in all)")
small = [torch.ones(1024, dtype=torch.float32).pin_memory() for _ in range(1024)]
big = torch.ones(1024 * 1024, dtype=torch.float32).pin_memory()
for name, f in [("1024 copies of 4 KiB", lambda: [s.to("cuda", non_blocking=True) for s in small]),
                ("1 copy of 4 MiB", lambda: big.to("cuda", non_blocking=True))]:
    ts = []
    for _ in range(7):
        torch.cuda.synchronize()
        t = time.perf_counter()
        r = f()
        torch.cuda.synchronize()
        ts.append((time.perf_counter() - t) * 1e3)
    print(f"{name:>22}: {statistics.median(ts):7.3f} ms (min {min(ts):.3f}, max {max(ts):.3f})")"#;

const NB_RUN: &str =
    "non_blocking=True, 256 MiB: time for .to() to return, then to finish (median of 7, ms)
pageable: returns after   40.622 ms, done after   40.820 ms
  pinned: returns after    0.014 ms, done after   40.168 ms
the timing trap: 20 matmuls of 2048 x 2048, float32
sync=False: loop     0.30 ms, synchronize     0.00 ms, item()    74.14 ms
sync=True: loop     0.37 ms, synchronize    83.89 ms, item()     0.06 ms
many small copies against one large one (pinned, 4 MiB in all)
  1024 copies of 4 KiB:   8.681 ms (min 8.598, max 9.576)
       1 copy of 4 MiB:   0.645 ms (min 0.644, max 0.691)";

/// On laptopone: which reads of a value wait for the GPU.
const READS_PY: &str = r#"import statistics, time
import torch

a = torch.randn(2048, 2048, device="cuda")
b = a @ a
torch.cuda.synchronize()
print(b[0, 0])  # the first print pays for Python's formatting code once
for name, read in [("print(b[0, 0])", lambda: print(b[0, 0], end="\r")),
                   ("b[0, 0].cpu()", lambda: b[0, 0].cpu()),
                   ("b[0, 0].item()", lambda: b[0, 0].item()),
                   ("b * 2", lambda: b * 2)]:
    back, left = [], []
    for _ in range(5):
        for _ in range(20):
            b = a @ a
        t = time.perf_counter()
        read()
        t1 = time.perf_counter()
        torch.cuda.synchronize()
        t2 = time.perf_counter()
        back.append((t1 - t) * 1e3); left.append((t2 - t1) * 1e3)
    print(f"{name:>15}: returns after {statistics.median(back):6.2f} ms, synchronize then waits {statistics.median(left):6.2f} ms")"#;

const READS_RUN: &str = " print(b[0, 0]): returns after  80.58 ms, synchronize then waits   0.04 ms
  b[0, 0].cpu(): returns after  81.05 ms, synchronize then waits   0.04 ms
 b[0, 0].item(): returns after  83.49 ms, synchronize then waits   0.04 ms
          b * 2: returns after   0.04 ms, synchronize then waits  81.21 ms";

/// On laptopone: a DataLoader with and without `pin_memory`.
const LOADER_PY: &str = r#"import torch
from torch.utils.data import DataLoader, TensorDataset

if __name__ == "__main__":
    ds = TensorDataset(torch.randn(1024, 3, 32, 32), torch.randint(0, 10, (1024,)))
    for pin in [False, True]:
        loader = DataLoader(ds, batch_size=256, num_workers=2, pin_memory=pin)
        x, y = next(iter(loader))
        print(f"pin_memory={pin}: x.is_pinned() = {x.is_pinned()}, y.is_pinned() = {y.is_pinned()}")
    x = x.to("cuda", non_blocking=True)
    print(x.device, x.shape)"#;

const LOADER_RUN: &str = "pin_memory=False: x.is_pinned() = False, y.is_pinned() = False
pin_memory=True: x.is_pinned() = True, y.is_pinned() = True
cuda:0 torch.Size([256, 3, 32, 32])";

// The numbers the text uses.

/// laptopone's link: 8 lanes at 8 GT/s, 128 of every 130 bits payload.
const LAPTOP_LANES: f64 = 8.0;
const LAPTOP_GTS: f64 = 8.0;
/// The best measured copy on laptopone, host to device, pinned, 256 MiB.
const LAPTOP_MEASURED: f64 = 6.68;
/// The images of the batch question: 256 × 3 × 224 × 224 `float32`.
const BATCH_IMAGES: f64 = 256.0;
const IMAGE_BYTES: f64 = 3.0 * 224.0 * 224.0 * 4.0;
/// Lesson 1's SAXPY copies: 1.2 GB.
const SAXPY_BYTES: f64 = 1.2e9;
/// The staged question: kernel and transfer times in ms, and streams.
const STAGED: (f64, f64, f64) = (20.0, 12.0, 4.0);

/// GB/s of a link: lanes × GT/s × 128 ÷ 130 ÷ 8 (PCIe 3.0 and later,
/// before 6.0, as Linux's `PCIE_SPEED2MBS_ENC` reduces them).
fn link_gbs(lanes: f64, gts: f64) -> f64 {
    lanes * gts * 128.0 / 130.0 / 8.0
}

#[allow(clippy::too_many_lines)]
fn transfers() -> Lesson {
    let ceiling = link_gbs(LAPTOP_LANES, LAPTOP_GTS);
    let batch_bytes = BATCH_IMAGES * IMAGE_BYTES;
    let batch_ms = batch_bytes / (ceiling * 1e9) * 1e3;
    let (te, tt, ns) = STAGED;
    let staged = te + tt / ns;
    let two = Streams::new(&fig("xfer-streams").set("mode", 1));
    let sync = Timer::new(&fig("xfer-sync"));
    let rows = sync.rows();
    let item = &rows[rows.len() - 1];
    let model_row = &rows[1];
    let mut with_acc = Timer::new(&fig("xfer-sync"));
    with_acc.acc = true;
    let bind = Budget::smallest_binding(0, true, 0);
    let budget = Budget::new(&fig("xfer-budget"));
    let path = Path::new(&fig("xfer-path"));
    let pageable_plan = path.plan();
    Lesson::new("gpus", "transfers", "Host and device: transfers and pinned memory", 25)
    .summary("Read your link's generation and lanes and price a copy over it, say why a copy from pageable memory goes through a staging buffer and what pinning costs, overlap copies with kernels on streams and predict the saving, find the line of a PyTorch step that pays for the GPU's work, and keep a step's transfers small.")
    .text(
        r#"
**Two memories, one link.** *GPU memory: global, shared, registers* allocated the device's memory with `cudaMalloc` and stopped at the edge of the card. This lesson crosses that edge. The CPU's memory (the **host**'s) and the GPU's (the **device**'s) are two separate memories, and in a machine like laptopone the only road between them is the PCI Express link. Every byte a kernel reads from your data was copied across it first, and every result you print came back across it.

The CUDA Runtime API v13.2 gives the plain copy:

```cpp
cudaError_t cudaMemcpy(void* dst, const void* src, size_t count, cudaMemcpyKind kind);
```

"Copies count bytes from the memory area pointed to by src to the memory area pointed to by dst", and the kind "must be one of cudaMemcpyHostToHost, cudaMemcpyHostToDevice, cudaMemcpyDeviceToHost", `cudaMemcpyDeviceToDevice` or `cudaMemcpyDefault`. Of the last: "Passing cudaMemcpyDefault is recommended, in which case the type of transfer is inferred from the pointer values", which works because on 64-bit Linux the host and the devices share one virtual address space (**unified virtual addressing**, Best Practices Guide v13.2, 10.1.4), so a pointer says which memory it is in. A pointer passed with the wrong kind is undefined behaviour.

*Why a GPU: throughput against latency* priced this road with the link at its ceiling: a SAXPY on 10⁸ floats moves 1.2 GB, 38 ms over PCIe 4.0 ×16, before the GPU computes anything. This lesson measures the road on laptopone, and shows how to spend less time on it and how to hide what is left.
"#,
    )
    .text(&format!(
        r#"
**The link: generations and lanes.** A PCIe link is a number of **lanes**, each a pair of one-way wires, and a **generation** that sets the rate a lane signals at, in gigatransfers a second. Not every transfer is payload: the line code spends bits on keeping the signal decodable. Linux 7.0 reduces each rate by its code in one macro, `PCIE_SPEED2MBS_ENC` in `drivers/pci/pci.h`:

```
2.5 GT/s  2500 × 8/10      (PCIe 1)
5.0 GT/s  5000 × 8/10      (PCIe 2)
8.0 GT/s  8000 × 128/130   (PCIe 3.0)
 16 GT/s 16000 × 128/130   (PCIe 4.0)
 32 GT/s 32000 × 128/130   (PCIe 5.0)
 64 GT/s 64000 × 1/1
```

in Mb/s a lane. Multiply by the lanes and divide by 8 for bytes: PCIe 3.0 ×16 is 15.75 GB/s, the "16 GB/s on the PCIe x16 Gen3" of the Best Practices Guide (10.1), against "898 GB/s on the NVIDIA Tesla V100" between that GPU and its own memory. Each lane carries both directions at once, so a copy in and a copy out can run together; the two-stream run below shows it on laptopone.

Laptopone's link, read without root on 10 December 2026:

```bash
{LINK_CMD}
```

```
{LINK_RUN}
```

The GPU could run PCIe 4.0 ("Device Max: 4") on 16 lanes, but the host side stops at 3, and only 8 lanes are connected. sysfs says the same from the other end, the port of the CPU the card hangs off (read a second time, with the GPU idle):

```bash
{SYSFS_CMD}
```

```
{SYSFS_RUN}
```

The port offers at most 8.0 GT/s on 8 lanes: laptopone's link is PCIe 3.0 ×8. Idle, both ends had dropped to 2.5 GT/s to save power, which is why you read the link while the card is busy (*Memory bandwidth and why more cores stop helping* said so); under the `nvidia-smi` query it was back at 3.0. What these files do not give, and what was not read: the link's full capability registers (`lspci -vv`), which were not tried.
"#
    ))
    .about(
        "ceiling",
        "What is the ceiling of laptopone's link, PCIe 3.0 ×8, in GB/s in each direction?",
        (ceiling * 100.0).round() / 100.0,
        0.02,
        "GB/s",
        &format!(
            "8 lanes × 8 000 Mb/s × 128 ÷ 130 = {} Mb/s, ÷ 8 bits = {} GB/s. That is half of a ×16 desktop slot of the same generation, and a quarter of PCIe 4.0 ×16.\n\nSo a batch of {} images of 3 × 224 × 224 in `float32`, {} bytes, takes at least {} ms to cross it, and lesson 1's 1.2 GB SAXPY at least {} ms instead of 38. The tempting answer, 15.75, counts the 16 lanes the GPU could use; a link runs at what both ends offer.",
            grouped((LAPTOP_LANES * LAPTOP_GTS * 1000.0 * 128.0 / 130.0).round() as u128),
            tidy(ceiling, 3),
            BATCH_IMAGES,
            grouped(batch_bytes as u128),
            tidy(batch_ms, 1),
            tidy(SAXPY_BYTES / (ceiling * 1e9) * 1e3, 0),
        ),
    )
    .hint("Lanes × rate × 128 ÷ 130 gives megabits a second; divide by 8 for bytes.")
    .text(&format!(
        r#"
**Pageable and pinned.** *Virtual memory and the page cache* showed that the kernel owns the mapping from your addresses to frames: it hands a frame out at the first touch, may write an idle anonymous page to swap and give its frame to someone else, and may move a page. The GPU's copy engine is a **DMA** engine: it reads the host's memory by *physical* address, on its own, while the CPU does something else. It cannot read a page that is not there, or follow a page that moved.

So there are two kinds of host memory. Ordinary memory from `malloc` or NumPy is **pageable**. The Programming Guide v13.2 (2.4.3): "Page-locked host memory is required for asynchronous copies between the CPU and GPU", because ordinary host memory "may be swapped to disk or physically relocated by the operating system". The CUDA Runtime API's page on synchronisation behaviour says what a copy from pageable memory does instead: the driver copies the buffer into **staging memory** that is pinned, and the DMA reads from there. "The function will return once the pageable buffer has been copied to the staging memory for DMA transfer", "but the DMA to final destination may not have completed." Every byte crosses the host's memory twice before it crosses the link.

**Pinned** (page-locked) memory is promised to stay where it is. The guide lists the calls: "`cudaMallocHost` allocates page-locked host memory"; "`cudaHostAlloc` defaults to the same behavior as `cudaMallocHost`, but also takes flags"; "`cudaFreeHost` frees memory allocated with `cudaMallocHost` or `cudaHostAlloc`"; "`cudaHostRegister` page-locks a range of existing memory allocated outside the CUDA API, such as with `malloc` or `mmap`". "Page-locked or pinned memory transfers attain the highest bandwidth between the host and the device" (Best Practices Guide 10.1.1).

Linux's own form of the promise is `mlock`, which by mlock(2) (man-pages 6.19) locks a range into RAM, "preventing that memory from being paged to the swap area", up to the `RLIMIT_MEMLOCK` soft limit (`ulimit -l`, 8 192 KiB on this server and on laptopone) for a process without `CAP_IPC_LOCK`. Run on this server (gcc 15.2, `-O2`):

```c
{LOCK_C}
```

```
{LOCK_RUN}
```

The 4 MiB locked as 4 100 kB: `mlock` rounds the range out to whole pages, and a buffer from `malloc` does not start on a page boundary. The 64 MiB was refused with `ENOMEM`, which the page gives for "tried to lock more memory than the limit permitted". CUDA's pinned memory is not held to this limit, at least on laptopone, and the pages read do not say how the driver pins it. On laptopone:

```python
{PINLCK_PY}
```

```
{PINLCK_RUN}
```

256 MiB pinned, past an 8 MiB limit, and the driver's pages show in neither `VmLck` nor `VmPin`: in this run, pinned memory was invisible to the place you would look for locked memory.
"#
    ))
    .choice(
        "staging",
        "Why does a `cudaMemcpy` from a NumPy array's buffer go through a staging buffer?",
        &[
            "Because the GPU cannot read 64-bit addresses, and the staging buffer is below 4 GB",
            "Because the DMA engine reads physical memory on its own, and a pageable page may be swapped out or moved while it reads; the driver copies into memory pinned for the purpose",
            "Because NumPy's arrays are not contiguous, and the staging buffer makes them so",
            "Because the link can only carry whole 2 MiB pages",
        ],
        1,
        "The copy engine works by itself, by physical address, while the CPU goes on. A pageable page is the kernel's to move: it \"may be swapped to disk or physically relocated by the operating system\" (Programming Guide 2.4.3), and nothing would tell the engine. So the driver keeps pinned staging memory, copies your buffer into it with the CPU, and lets the engine read from there.\n\nA NumPy array's buffer is already one block, so contiguity is not the reason; and addresses are not the issue, as the GPU shares one 64-bit virtual address space with the host (unified virtual addressing). The cost of staging is the extra pass through the host's memory, on the CPU, and that the host thread is busy doing it.",
    )
    .figure(
        fig("xfer-path"),
        "A model of one copy of 8 MiB, host to device, in chunks of 1 MiB. Pick the buffer and the call, then press Step. From pageable memory the host thread copies each chunk into a pinned staging buffer of two chunks (S), the DMA engine carries it over the link, and the thread waits (W) for a free slot; from pinned memory the engine reads the buffer itself. Once the call has returned, the thread is free to compute (C). A tick is half the time the link takes for a chunk: the CPU's copy into staging is the model's choice at twice the link's speed, and the size of the driver's real staging buffer is not documented in the pages read. `cudaMemcpyAsync` from pageable memory is modelled as the synchronous copy, which the API page allows (\"might be synchronous\") and laptopone's run showed.",
    )
    .goal(
        "hostfree",
        "Make the copy run to the end without the host thread ever staging or waiting.",
        fig("xfer-path"),
        "done=1&blocked=0",
        &format!(
            "Pinned memory and `cudaMemcpyAsync`. The call queues the copy and returns at once: the Best Practices Guide (10.1.2) shows `cudaMemcpyAsync` followed by a kernel and `cpuFunction()`, and \"the memory copy and kernel both return control to the host immediately\", so the CPU function overlaps both. All {} ticks of the copy are yours.\n\nPinned memory with `cudaMemcpy` is the tempting answer: no staging, but \"For transfers from pinned host memory to device memory, the function is synchronous with respect to the host\": the thread waits all {} ticks. And pageable memory with either call keeps the thread copying into staging. Asynchrony needs both halves, the pinned buffer and the asynchronous call; it also means the buffer must not be changed before the copy is done.",
            Path::new(&fig("xfer-path").set("pinned", 1)).plan().end,
            Path::new(&fig("xfer-path").set("pinned", 1)).plan().end,
        ),
    )
    .hint("Try each of the four pairs of buffer and call, and watch the host thread's row.")
    .goal(
        "early",
        "With `cudaMemcpy`, reach a moment when the call has returned but the last bytes have not yet reached the device.",
        fig("xfer-path"),
        "call=memcpy&early=1",
        &format!(
            "Pageable memory, at tick {} to {}. The call returns once the last chunk is in the staging buffer, while the engine still carries the last two chunks: the API page's \"return once the pageable buffer has been copied to the staging memory\", \"but the DMA to final destination may not have completed.\" Your buffer is free to change, since its bytes are already in the staging buffer, and the device's copy will be right by the time a kernel queued after it reads it.\n\nThe Best Practices Guide (10.1.2) says of `cudaMemcpy` that \"control is returned to the host thread only after the data transfer is complete\"; the API reference is more exact for this case, and the model follows it. From pinned memory `cudaMemcpy` never returns early. Note the cost the readout counts: from pageable memory the CPU copied all 8 MiB once more, {} ticks of the host thread's time.",
            pageable_plan.ret,
            pageable_plan.end - 1,
            pageable_plan.stage.len(),
        ),
    )
    .hint("Step a pageable copy and watch for the tick at which the readout says the call has returned.")
    .text(&format!(
        r#"
**Measured on laptopone.** The program of the task below copies 64 MiB both ways from a `malloc` buffer and from a `cudaMallocHost` one, timing each with CUDA events, the median of seven. On laptopone, RTX 3050 Ti Laptop GPU, CUDA 13.2 (`nvcc -O2 -arch=sm_86`):

```
{XFER_RUN}
```

And from PyTorch 2.15.0, a `uint8` tensor from ordinary and from pinned memory, `.to("cuda")` timed between two `torch.cuda.synchronize()` calls:

```
{COPY_RUN}
```

Three things to read. The best copy, {LAPTOP_MEASURED} GB/s, is {} of the link's ceiling of {} GB/s: the ceiling counts only the line code, not the packets' own overhead. Small copies are slower: 1 MiB reached 5.77 GB/s pinned, because a fixed cost a copy weighs more. And on this machine pinning gained less as copies grew: 21% at 1 MiB (5.77 against 4.78 GB/s), 9% at 16 MiB, and 1 to 2% at 64 and 256 MiB. One explanation fits, though the host's own copying was not measured: the CPU fills the staging buffer faster than an 8-lane PCIe 3.0 link drains it, so the staging hides behind the link, as in the figure's model. A 16-lane PCIe 4.0 or 5.0 link drains it four to eight times faster; the run says nothing about such a machine, so measure there before you count on either result. The large spread of one pageable run (131 ms at most against a 40 ms median) is that run's: a disturbance, which is why these are medians.
"#,
        pct(LAPTOP_MEASURED / ceiling),
        tidy(ceiling, 2),
    ))
    .text(
        r#"
**What pinning costs.** Pinned pages are taken out of the kernel's hands: it can no longer swap them or reclaim them for the page cache. The Best Practices Guide (10.1.1): "Pinned memory should not be overused. Excessive use can reduce overall system performance because pinned memory is a scarce resource", and "how much is too much is difficult to know in advance." The Runtime API on `cudaMallocHost`: "Page-locking excessive amounts of memory with cudaMallocHost() may degrade system performance", and so "this function is best used sparingly to allocate staging areas for data exchange between host and device." PyTorch's "CUDA semantics" note (2.15): "If you overuse pinned memory, it can cause serious problems when running low on RAM, and you should be aware that pinning is often an expensive operation."

So pin a few buffers and reuse them; do not pin every tensor you make. Pinning itself is a copy: `tensor.pin_memory()` "returns a copy of the object, with data put in a pinned region" (the same note). And on laptopone's 14 GB, a loader that keeps 2 GiB of batches pinned has taken 2 GiB the kernel can no longer use for the page cache that serves your Parquet files.
"#,
    )
    .task(&format!(
        r#"
Measure your own link. On laptopone, in a folder of your own, read the link while it is busy, then save the two programs and run them. The C++ one needs the CUDA Toolkit, which *Writing and launching a kernel* installs: compile it once that is done. The PyTorch one runs now, in the virtual environment of *Where the time goes in a training step* (PyTorch 2.15.0).

`xfer.cu`:

```cpp
{XFER_CU}
```

`xfer.py`:

```python
{COPY_PY}
```

```bash
nvidia-smi --query-gpu=pcie.link.gen.current,pcie.link.width.current --format=csv
python3 xfer.py
nvcc -O2 -arch=sm_86 -o xfer xfer.cu
./xfer
```

Before you trust a number, check that nothing else uses the GPU (`nvidia-smi` lists the processes) and that the laptop is on mains power (`cat /sys/class/power_supply/A*/online` prints 1). Write down your best pinned rate against the ceiling of your link, and the gap between pageable and pinned at 1 MiB and at 256 MiB. laptoptwo's MX150 runs neither PyTorch 2.15 on CUDA nor CUDA 13; laptopthree and the Mac have no Nvidia GPU.
"#
    ))
    .text(&format!(
        r#"
**Streams: queues of work.** A copy that returns at once is only useful if something else runs meanwhile. The Programming Guide v13.2 (2.3.2): "a CUDA stream is an abstraction which allows the programmer to express a sequence of operations", and "The order of execution of operations in a stream is sequential." Operations in *different* streams may run at once: when several have work, "the runtime will select a task to execute from the streams that have work available." `cudaStreamCreate` "Creates a new asynchronous stream"; a kernel goes on one with the fourth launch parameter, `kernel<<<grid, block, 0, stream>>>`, and "The kernel launch is asynchronous and the function call returns immediately" (2.3.2.2); a copy with

```cpp
cudaError_t cudaMemcpyAsync(void* dst, const void* src, size_t count, cudaMemcpyKind kind, cudaStream_t stream = 0);
```

which is "asynchronous with respect to the host, so the call may return before the copy is complete", and "If kind is cudaMemcpyHostToDevice or cudaMemcpyDeviceToHost and the stream is non-zero", "the copy may overlap with operations in other streams." "The `cudaStreamSynchronize()` function will block until all the work in the stream has completed" (2.3.2.4); `cudaStreamQuery` asks without waiting.

Three rules decide what overlaps. The host memory must be pinned ("the asynchronous transfer version requires pinned host memory", Best Practices 10.1.2). The device needs copy engines: "Whether a device has this capability is indicated by the asyncEngineCount field of the cudaDeviceProp structure", and laptopone's is 2: two copy engines, and the two-stream run shows a copy in and a copy out running at once. And not the **default stream**: the **legacy default stream** (stream 0) "is a blocking stream" that synchronises with all other blocking streams (Programming Guide 2.3.6.1), and so "kernel calls that use the default stream begin only after all preceding calls on the device (in any stream) have completed" (Best Practices 10.1.2). The nvcc option `--default-stream per-thread` gives each host thread its own default stream instead (2.3.6.2).

The program above ran two batches of 32 MiB, each copied in, processed by a kernel and copied out, on one stream and on two: {} ms against {} ms, medians on laptopone. The next figure is that schedule as a model.
"#,
        "21.76",
        "16.44",
    ))
    .figure(
        fig("xfer-streams"),
        "A model of two batches, each a copy in, a kernel and a copy out, queued in that order, batch 1 then batch 2. Each copy takes 5 ms (the model's choice, about laptopone's 32 MiB at its measured rate); you set the kernel's time. The rules: a stream runs its operations in order; there is one copy engine for each direction (laptopone's asyncEngineCount of 2) and one kernel runs at a time (the model's simplification: a GPU can run kernels of two streams at once when both fit); an engine serves its operations in the order they were queued; an operation on the legacy default stream waits for everything queued before it, and everything queued after it on another blocking stream waits for it; and from pageable memory each copy holds the host until it ends, so nothing behind it is queued sooner. The bar under the time line is the same work on one stream.",
    )
    .goal(
        "hide",
        "On two streams with pinned memory, find the shortest kernel at which the overlap saves a whole batch's two copies, 10 ms.",
        fig("xfer-streams").set("mode", 1),
        "mode=two&pinned=1&kernel=5&saved=10",
        &format!(
            "5 ms. While batch 1's kernel runs, batch 2's copy in runs on the other engine; while batch 2's kernel runs, batch 1's copy out does. Each hides at most a kernel's length, so the saving is 5 + k ms until the kernel is as long as a copy, and 10 ms from there on: two batches in 20 ms instead of 30.\n\nWith a 1 ms kernel the saving is {} ms, which is what laptopone measured with its 0.86 ms kernel: {} ms on one stream against {} on two, where the model gives {} and {}. The model's 0.6 ms less on two streams probably comes from its assumption that each direction keeps its full rate while the other runs; the run does not show which.\n\nPut batch 2 on the default stream and the saving is 0: its copy waits for everything before it. Untick pinned memory and it is 0 again: the host is held by each copy and queues the next batch only when the first is done.",
            tidy(two.saved(), 2),
            "21.76",
            "16.44",
            tidy(Streams::with_kernel(0, 0.86).total(), 2),
            tidy(Streams::with_kernel(1, 0.86).total(), 2),
        ),
    )
    .hint("Raise the kernel's time half a millisecond at a time from 1 and watch the saving.")
    .about(
        "staged",
        &format!(
            "The Best Practices Guide (10.1.2) estimates a staged copy and execute: data cut into nStreams chunks, each copied and processed on its own stream. A kernel takes tE = {} ms on the whole data and the transfer tT = {} ms. What is the guide's estimate for nStreams = {}, in ms?",
            tidy(te, 0),
            tidy(tt, 0),
            tidy(ns, 0),
        ),
        staged,
        0.05,
        "ms",
        &format!(
            "{} ms. The guide: if the execution time exceeds the transfer time, \"a rough estimate for the overall time is tE + tT/nStreams for the staged version versus tE + tT for the sequential version\": {} + {} ÷ {} = {}, against {}. Only the first chunk's copy is not hidden behind a kernel.\n\nWhen the transfer is the longer of the two the roles swap, \"tT + tE/nStreams\". Either way the larger of the two is paid in full: overlap hides the smaller, it never makes the larger shorter. And the guide's own condition, that the times are \"comparable\", is why the estimate is rough: each chunk's kernel has its own launch and its own ramp.",
            tidy(staged, 2),
            tidy(te, 0),
            tidy(tt, 0),
            tidy(ns, 0),
            tidy(staged, 2),
            tidy(te + tt, 0),
        ),
    )
    .hint("Which is longer, tE or tT? Then use the guide's estimate for that case.")
    .text(&format!(
        r#"
**What the host sees, from PyTorch.** Kernel launches are "asynchronous with respect to the host" (Runtime API, synchronisation behaviour). *Where the time goes in a training step* met the consequence, from PyTorch's note "CUDA semantics": GPU work is queued, "PyTorch automatically performs necessary synchronization when copying data between CPU and GPU", and so "time measurements without synchronizations are not accurate." Here is the mechanism under that note.

`x.to("cuda", non_blocking=True)`: the `Tensor.to` page (2.15) says "the function attempts to perform the conversion asynchronously with respect to the host, if possible", and "This asynchronous behavior applies to both pinned and pageable memory." Under it, `Copy.cu` at v2.15.0 calls `cudaMemcpyAsync(dst, src, nbytes, kind, stream)` when `non_blocking` is set, and then records an event for the host buffer with PyTorch's host allocator. Without it, it calls `at::cuda::memcpy_and_sync` (`c10/cuda/CUDAFunctions.h`), which is the same `cudaMemcpyAsync` followed by `cudaStreamSynchronize`. Whether the host waits is then CUDA's rule above: from pageable memory the copy "might be synchronous". On laptopone, 256 MiB:

```python
{NB_PY}
```

```
{NB_RUN}
```

From pageable memory `non_blocking=True` returned after 40.6 ms of 40.8: it waited for the staging, as in the figure, and only the last 0.2 ms ran behind it. From pinned memory it returned in 0.014 ms. The documentation's "applies to both" is true of the call PyTorch makes; what you get from it depends on the memory.

The other way, device to host, needs care: by the two rules above, a `non_blocking=True` copy into pinned memory returns before its bytes have arrived, so read the host tensor only after a synchronisation. And the lines that need a *value* on the host wait for everything queued before them, as this run shows (the four lines it prints, the tensor itself left out):

```python
{READS_PY}
```

```
{READS_RUN}
```

`print`, `.cpu()` and `.item()` each waited about 80 ms, the twenty products queued before them; `b * 2` only queued one more kernel and returned in 0.04 ms, and the synchronisation after it paid instead.
"#
    ))
    .figure(
        fig("xfer-sync"),
        "A model of one training step on one stream. Each line costs the host its launching time (the model's choices: 0.1 ms for the copy, 3 for the forward pass, 0.3 for the accuracy and the loss, 4 for the backward pass, 2 for the optimiser, 0.1 for the last line), and queues GPU work that starts when the launching ends or the GPU is free, whichever is later: 5 ms of copy, 20 of forward, 0.2 for the accuracy, 1 for the loss, 40 of backward, 6 for the optimiser. A line that reads a value waits for all queued work; a copy from pageable memory holds the host until it lands. The timer is a wall clock around each line; press the line you think pays for the GPU's work.",
    )
    .goal(
        "pays",
        "With a pinned batch, no accuracy line and the loss read each step, press the line that a wall-clock timer charges with most of the GPU's work.",
        fig("xfer-sync"),
        "blame=item&pinned=1&acc=0&read=1",
        &format!(
            "`total += loss.item()`: the timer gives it {} ms for a copy of four bytes, because it waits for the {} ms of kernels still queued. `y = model(x)` is charged its {} ms of launching, while its kernels run for {} ms.\n\nTurn on the accuracy line and the bill splits: the accuracy's `.item()` pays for the copy and the forward pass, the loss's for the rest, and the step grows from {} to {} ms, because the host stops queuing while it waits, and the GPU then waits for the next launches: the classic cost of a metric computed on the host every iteration. Turn off reading the loss (`total += loss.detach()`, summed on the GPU) and no line waits: the step's work is all queued, and the wait moves to whichever later line reads a value.",
            tidy(item.timer, 1),
            tidy(sync.queued_at(rows.len() - 1), 1),
            tidy(model_row.timer, 1),
            tidy(model_row.gpu, 0),
            tidy(sync.step(), 1),
            tidy(with_acc.step(), 1),
        ),
    )
    .hint("A line that needs a number on the host cannot return before the GPU has computed it, and everything queued before it.")
    .multi(
        "syncs",
        "In PyTorch 2.15 on a CUDA device, which of these make the host thread wait for the GPU's queued work (or for a copy) before returning?",
        &[
            "`loss.item()`",
            "`print(loss)`",
            "`y = model(x)` with `x` already on the device",
            "`x = xb.to(\"cuda\", non_blocking=True)` with `xb` in pageable memory",
            "`x = xb.to(\"cuda\", non_blocking=True)` with `xb` pinned",
            "`torch.cuda.synchronize()`",
        ],
        &[0, 1, 3, 5],
        "`item()` and `print` need the value on the host: on laptopone each waited about 80 ms for the products queued before it. `synchronize()` waits by definition. The pageable copy waited for its staging: it returned after 40.6 ms of a 40.8 ms copy, `non_blocking` notwithstanding.\n\nThe forward pass only queues kernels (unless something inside it reads a value, such as a data-dependent `if` on a CUDA tensor), and the pinned copy returned in 0.014 ms. That a line returns quickly is what makes the timer lie, and what lets the host run ahead and keep the GPU fed.",
    )
    .text(&format!(
        r#"
**Keep the data on the device.** The Best Practices Guide's rules for the link (10.1): "it is important to minimize data transfer between the host and the device"; "Intermediate data structures should be created in device memory, operated on by the device", and never copied to the host; and "batching many small transfers into one larger transfer performs significantly better than making each transfer separately". On laptopone, from the run above: 1 024 pinned copies of 4 KiB took 8.68 ms, about 8.5 µs each, where one copy of the same 4 MiB took 0.645 ms, thirteen times less. Each call pays a fixed cost (Python's, PyTorch's and CUDA's together; this run does not split them) before its first byte moves.

In a training loop this means: copy each batch in once, keep the model, the optimiser's state and the metrics on the device, and bring back one number now and then. A running loss summed with `total += loss.detach()` and read once an epoch costs nothing a step; `total += loss.item()` costs a synchronisation a step, and an accuracy computed on the host costs a second one in the middle of the step.

**The loader's half.** `DataLoader(..., pin_memory=True)`: "the data loader will copy Tensors into device/CUDA pinned memory before returning them" (the `torch.utils.data` page, 2.15), so that `.to("cuda", non_blocking=True)` can then return at once. *Data loading as the usual bottleneck* showed the thread that does it. On laptopone:

```python
{LOADER_PY}
```

```
{LOADER_RUN}
```

A custom batch type is pinned only if it has a `pin_memory()` method of its own: otherwise "the pinning logic will not recognize them". And every pinned batch waiting in the queue is pinned memory, priced above.
"#
    ))
    .figure(
        fig("xfer-budget").set("trips", 1),
        "A model of a training step's budget. A batch of B images of 3 × 224 × 224 in `float32` (602 112 bytes each) is copied in at the link's rate, plus a fixed 0.01 ms a copy; the kernels take 2 ms plus 0.05 ms an image (the model's choices: a small model); each round trip (a value read on the host in mid-step) costs 0.01 ms and 0.5 ms of the GPU waiting for the next launches. With overlap (a pinned batch, copied on a second stream while the last one computes) a step is the longer of the copy and the computing; without, their sum. The share is the part of the step in which the GPU is not computing; the curve is the throughput at every batch size for the link and settings you chose. laptopone's rate is its measured 6.68 GB/s; the two desktop links are at their ceilings.",
    )
    .goal(
        "under5",
        "Bring the share of the step lost to transfers below 5%.",
        fig("xfer-budget").set("trips", 1),
        "under5=1",
        &format!(
            "Remove the round trip. With one, the GPU waits 0.51 ms of a {} ms step, {}; with none, the copy hides wholly behind the kernels and the share is 0. A larger batch also works, more slowly: the round trip's cost is fixed, so it falls below 5% of the step only from {} images on.\n\nTurning overlap off is the wrong way: then the copy itself, {} ms, is in the step. And on laptopone's link no setting with overlap off gets under 5%: the copy of an image takes longer there than its kernels.",
            tidy(budget.step(), 2),
            pct(budget.share()),
            Budget::smallest_under5(1, true, 1),
            tidy(budget.copy(), 2),
        ),
    )
    .hint("What does the GPU wait for in this step that is not a copy?")
    .about(
        "bind",
        "Pick laptopone's link, overlap on and no round trips. From which batch size on does the link, not the GPU, set the step's time?",
        f64::from(bind),
        2.0,
        "images",
        &format!(
            "{bind}. The copy takes 0.01 + B × 602 112 ÷ 6.68 GB/s = 0.01 + {} ms × B, the kernels 2 + 0.05 × B ms. The copy is the longer once 0.0401 × B > 1.99, from B = {} on. Below that the fixed 2 ms of the kernels hides the copy; above it, each extra image adds {} ms of copy and only 0.05 ms of compute, and the GPU waits for the link.\n\nOn PCIe 4.0 ×16 an image's copy takes {} ms, less than its 0.05 ms of compute, and the link never binds: the same model on a desktop slot is the GPU's to set. On laptopone, sending the images as `uint8` and converting on the device would cut the copy by four, the cheapest speed-up this figure does not model.",
            tidy(IMAGE_BYTES / 6.68e9 * 1e3, 4),
            bind,
            tidy(IMAGE_BYTES / 6.68e9 * 1e3, 3),
            tidy(IMAGE_BYTES / 31.5e9 * 1e3, 3),
        ),
    )
    .with(fig("xfer-budget").set("link", 0).set("trips", 0))
    .hint("Move the batch size and watch where the copy bar becomes longer than the kernels' bar.")
    .text(
        r#"
**Other roads, by name.** Four ways round an explicit copy, each with its own page:

- **Unified memory** (`cudaMallocManaged`, from *GPU memory: global, shared, registers*): one pointer for both sides, with managed memory "migrated or accessed at the granularity of memory pages" when the other side touches it (Programming Guide 2.4.2.2). The copy is still made, page by page, at the first touch, unless `cudaMemPrefetchAsync` starts it ahead (2.4.2.4).
- **Zero copy** (mapped pinned memory, `cudaHostAlloc` with `cudaHostAllocMapped`): "It enables GPU threads to directly access host memory" (Best Practices 10.1.3), every access crossing the link: "These operations have higher latency and lower bandwidth compared to accessing device memory" (Programming Guide 2.4.3.1). "On discrete GPUs, mapped pinned memory is advantageous only in certain cases"; on **integrated** GPUs, which share the host's memory, "mapped pinned memory is always a performance gain because it avoids superfluous copies".
- **Peer to peer**: copies between two GPUs of one machine, without the host. *More than one GPU in a machine* takes them up.
- **GPUDirect Storage**: NVIDIA's Overview Guide (v1.20): it "enables a direct data path for direct memory access (DMA) transfers between GPU memory and storage, which avoids a bounce buffer through the CPU", through its cuFile API. None of the course's laptops was checked for it.
"#,
    )
    .text(
        r#"
**What you can do now**

- Read a GPU's link generation and lanes with `nvidia-smi` and sysfs, at both ends and while busy, and work out its ceiling in each direction.
- Say why a copy from pageable memory goes through pinned staging, what `cudaMallocHost`, `cudaHostAlloc` and `cudaHostRegister` give you, and what pinning takes from the rest of the machine.
- Predict when `cudaMemcpy`, `cudaMemcpyAsync` and PyTorch's `non_blocking=True` return, for pageable and pinned memory.
- Put copies and kernels on streams so that they overlap, estimate the saving, and spot the default stream or pageable memory that prevents it.
- Find the line of a PyTorch step that pays for the GPU's work, and remove the host round trips that make the GPU wait.
- Price a step's transfers against its kernels, and find the batch size at which the link binds.

Next: Writing and launching a kernel.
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

/// A share as a percentage to one decimal: "12.5%".
fn pct(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 1))
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-6)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

// One copy, pageable or pinned.

/// Chunks of 1 MiB in the copy, and slots of the staging buffer.
const CHUNKS: u32 = 8;
const SLOTS: usize = 2;

/// When each part of one copy happens, in ticks.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// Each chunk's copy into staging (pageable only).
    pub stage: Vec<(u32, u32)>,
    /// Each chunk's DMA over the link.
    pub dma: Vec<(u32, u32)>,
    /// When the call returns to the host.
    pub ret: u32,
    /// When the last byte has landed.
    pub end: u32,
}

/// One copy of 8 MiB, host to device, tick by tick.
#[derive(Clone, Debug)]
pub struct Path {
    pinned: bool,
    asynch: bool,
    t: u32,
}

/// What the host thread does in a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Host {
    Staging,
    Waiting,
    Computing,
}

impl Path {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            pinned: spec.number("pinned", 0.0) > 0.5,
            asynch: spec.number("async", 0.0) > 0.5,
            t: 0,
        }
    }

    /// The schedule for the buffer and call chosen.
    pub fn plan(&self) -> Plan {
        if self.pinned {
            let dma = (0..CHUNKS).map(|i| (2 * i, 2 * i + 2)).collect();
            return Plan {
                stage: Vec::new(),
                dma,
                ret: if self.asynch { 0 } else { 2 * CHUNKS },
                end: 2 * CHUNKS,
            };
        }
        // Pageable: either call stages every chunk before it returns.
        let (mut stage, mut dma) = (Vec::new(), Vec::new());
        let mut free = [0u32; SLOTS];
        let (mut prev, mut engine) = (0, 0);
        for i in 0..CHUNKS as usize {
            let s = prev.max(free[i % SLOTS]);
            let e = s + 1;
            let ds = e.max(engine);
            let de = ds + 2;
            free[i % SLOTS] = de;
            engine = de;
            prev = e;
            stage.push((s, e));
            dma.push((ds, de));
        }
        Plan {
            stage,
            dma,
            ret: prev,
            end: engine,
        }
    }

    fn host_at(plan: &Plan, k: u32) -> Host {
        if k >= plan.ret {
            Host::Computing
        } else if plan.stage.iter().any(|&(s, e)| s <= k && k < e) {
            Host::Staging
        } else {
            Host::Waiting
        }
    }

    fn done(&self) -> bool {
        self.t >= self.plan().end
    }

    fn returned(&self) -> bool {
        self.t >= self.plan().ret
    }

    /// Ticks so far in which the host thread staged or waited.
    fn blocked(&self) -> u32 {
        let p = self.plan();
        (0..self.t)
            .filter(|&k| Self::host_at(&p, k) != Host::Computing)
            .count() as u32
    }

    fn computed(&self) -> u32 {
        self.t - self.blocked()
    }

    fn staged(&self) -> usize {
        self.plan()
            .stage
            .iter()
            .filter(|&&(_, e)| e <= self.t)
            .count()
    }

    fn landed(&self) -> usize {
        self.plan()
            .dma
            .iter()
            .filter(|&&(_, e)| e <= self.t)
            .count()
    }

    fn call(&self) -> &'static str {
        if self.asynch {
            "cudaMemcpyAsync"
        } else {
            "cudaMemcpy"
        }
    }
}

impl Figure for Path {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p = self.plan();
        let x0 = 96.0;
        let cw = 36.0;
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} from a {} buffer, 8 MiB",
                self.call(),
                if self.pinned { "pinned" } else { "pageable" }
            ),
        );
        // The host buffer.
        svg.text((8.0, 46.0), "lf-small", "host buffer");
        for i in 0..CHUNKS {
            let gone = if self.pinned {
                p.dma[i as usize].0 < self.t
            } else {
                p.stage[i as usize].1 <= self.t
            };
            let x = x0 + cw * f64::from(i);
            svg.rect(
                (x, 30.0, cw - 4.0, 24.0),
                3.0,
                if gone { "lf-soft" } else { "lf-c1" },
            );
            svg.text(
                (x + cw / 2.0 - 2.0, 46.0),
                "lf-mid lf-small",
                &i.to_string(),
            );
        }
        // The staging buffer.
        svg.text((8.0, 82.0), "lf-small", "staging");
        if self.pinned {
            svg.text(
                (x0, 82.0),
                "lf-small lf-muted",
                "none: the engine reads the buffer itself",
            );
        } else {
            for slot in 0..SLOTS {
                let x = x0 + 112.0 * slot as f64;
                let held = (0..CHUNKS as usize)
                    .find(|&i| i % SLOTS == slot && p.stage[i].1 <= self.t && self.t < p.dma[i].1);
                svg.rect(
                    (x, 66.0, 104.0, 24.0),
                    3.0,
                    if held.is_some() { "lf-c3" } else { "lf-box" },
                );
                svg.text(
                    (x + 52.0, 82.0),
                    "lf-mid lf-small",
                    &match held {
                        Some(i) => format!("chunk {i}"),
                        None => "free".to_owned(),
                    },
                );
            }
            svg.text((x0 + 232.0, 82.0), "lf-small lf-muted", "pinned");
        }
        // The device.
        svg.text((8.0, 128.0), "lf-small", "device");
        for i in 0..CHUNKS as usize {
            let (ds, de) = p.dma[i];
            let x = x0 + cw * i as f64;
            let class = if de <= self.t {
                "lf-c2"
            } else if ds <= self.t && self.t < de {
                "lf-box lf-chosen"
            } else {
                "lf-box"
            };
            svg.rect((x, 112.0, cw - 4.0, 24.0), 3.0, class);
            svg.text(
                (x + cw / 2.0 - 2.0, 128.0),
                "lf-mid lf-small",
                &i.to_string(),
            );
        }
        svg.arrow((26.0, 92.0), (26.0, 110.0), "lf-line");
        svg.text((36.0, 104.0), "lf-tiny lf-muted", "PCIe");
        // The time lines.
        let tw = 16.0;
        svg.text((8.0, 170.0), "lf-small", "host thread");
        svg.text((8.0, 200.0), "lf-small", "DMA engine");
        for k in 0..p.end {
            let x = x0 + tw * f64::from(k);
            if k < self.t {
                let h = Self::host_at(&p, k);
                let (class, letter) = match h {
                    Host::Staging => ("lf-c3", "S"),
                    Host::Waiting => ("lf-soft", "W"),
                    Host::Computing => ("lf-fill-good", "C"),
                };
                svg.rect((x, 156.0, tw - 2.0, 20.0), 2.0, class);
                svg.text((x + tw / 2.0 - 1.0, 170.0), "lf-mid lf-small", letter);
                if let Some(i) = p.dma.iter().position(|&(s, e)| s <= k && k < e) {
                    svg.rect((x, 186.0, tw - 2.0, 20.0), 2.0, "lf-c2");
                    svg.text(
                        (x + tw / 2.0 - 1.0, 200.0),
                        "lf-mid lf-small",
                        &i.to_string(),
                    );
                }
            } else {
                svg.rect((x, 156.0, tw - 2.0, 20.0), 2.0, "lf-box");
                svg.rect((x, 186.0, tw - 2.0, 20.0), 2.0, "lf-box");
            }
        }
        if p.ret > 0 && p.ret <= p.end {
            let x = x0 + tw * f64::from(p.ret) - 1.0;
            svg.line((x, 150.0), (x, 212.0), "lf-accent-line lf-dash");
            svg.text((x, 226.0), "lf-mid lf-small lf-accent", "returns");
        }
        svg.text(
            (8.0, 244.0),
            "lf-small lf-muted",
            "S copies into staging, W waits, C is free to compute",
        );
        svg.text(
            (8.0, 268.0),
            "lf-small",
            &format!(
                "tick {} of {}: {} of 8 MiB on the device",
                self.t,
                p.end,
                self.landed()
            ),
        );
        svg.text(
            (8.0, 290.0),
            "lf-small",
            &format!(
                "host: {} ticks staging or waiting, {} computing",
                self.blocked(),
                self.computed()
            ),
        );
        svg.text(
            (8.0, 314.0),
            if self.done() {
                "lf-small lf-bold lf-good"
            } else {
                "lf-small lf-bold"
            },
            &if self.done() {
                format!("done; the CPU copied {} MiB a second time", self.staged())
            } else if self.returned() {
                "the call has returned; the copy goes on".to_owned()
            } else {
                "the call has not returned yet".to_owned()
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "buffer",
                "Host buffer",
                &["pageable", "pinned"],
                usize::from(self.pinned),
            ),
            pick(
                "call",
                "Call",
                &["cudaMemcpy", "cudaMemcpyAsync"],
                usize::from(self.asynch),
            ),
            button("step", "Step", !self.done()),
            button("reset", "Reset", self.t > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("buffer") {
            self.pinned = k == 1;
            self.t = 0;
        }
        if let Some(k) = action.picked("call") {
            self.asynch = k == 1;
            self.t = 0;
        }
        match action.pressed() {
            Some("step") if !self.done() => self.t += 1,
            Some("reset") => self.t = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let p = self.plan();
        let host = if self.t == 0 {
            "has not started".to_owned()
        } else {
            match Self::host_at(&p, self.t - 1) {
                Host::Staging => "is copying a chunk into the staging buffer".to_owned(),
                Host::Waiting => "is waiting inside the call".to_owned(),
                Host::Computing => "is free and computing".to_owned(),
            }
        };
        format!(
            "{} from a {} buffer, tick {} of {}: the host thread {}, {} of 8 MiB have reached the device, the CPU has copied {} MiB into staging, the thread has spent {} ticks staging or waiting and {} computing, and the call {}.",
            self.call(),
            if self.pinned { "pinned" } else { "pageable" },
            self.t,
            p.end,
            host,
            self.landed(),
            self.staged(),
            self.blocked(),
            self.computed(),
            if self.returned() {
                format!("returned at tick {}", p.ret)
            } else {
                "has not returned".to_owned()
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "done" => flag(want, self.done()),
            "blocked" => is(want, f64::from(self.blocked())),
            "early" => flag(want, self.returned() && !self.done()),
            "pinned" => flag(want, self.pinned),
            "call" => want == if self.asynch { "async" } else { "memcpy" },
            "staged" => is(want, self.staged() as f64),
            _ => false,
        })
    }
}

// Two batches on streams.

/// A copy's time in the stream model, in ms.
const COPY_MS: f64 = 5.0;
/// The modes: one stream, two streams, batch 2 on the legacy default stream.
const MODES: [(&str, &str); 3] = [
    ("one stream", "one"),
    ("two streams", "two"),
    ("batch 2 on stream 0", "default"),
];
const OPS: [&str; 3] = ["in", "k", "out"];

/// Two batches of copy in, kernel and copy out.
#[derive(Clone, Debug)]
pub struct Streams {
    mode: usize,
    pinned: bool,
    /// The kernel's time, ms, in half steps.
    kernel: f64,
}

impl Streams {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            mode: stop(spec.number("mode", 0.0), 0, 2) as usize,
            pinned: spec.number("pinned", 1.0) > 0.5,
            kernel: half(spec.number("kernel", 1.0)),
        }
    }

    fn with_kernel(mode: usize, kernel: f64) -> Self {
        Self {
            mode,
            pinned: true,
            kernel,
        }
    }

    /// Each operation's stream (0 is the legacy default stream).
    fn stream(&self, batch: usize) -> usize {
        match (self.mode, batch) {
            (0, _) | (_, 0) => 1,
            (1, _) => 2,
            _ => 0,
        }
    }

    /// Start and end of the six operations, in the order queued.
    pub fn schedule(&self) -> [(f64, f64); 6] {
        let mut out = [(0.0, 0.0); 6];
        let mut host = 0.0f64;
        let mut engine = [0.0f64; 3];
        let mut last = [0.0f64; 3];
        let mut default_end: Option<f64> = None;
        for i in 0..6 {
            let (batch, kind) = (i / 3, i % 3);
            let s = self.stream(batch);
            let dur = if kind == 1 { self.kernel } else { COPY_MS };
            let mut start = host.max(last[s]).max(engine[kind]);
            if s == 0 {
                start = out[..i].iter().fold(start, |a, &(_, e)| a.max(e));
            }
            if let Some(e) = default_end {
                start = start.max(e);
            }
            let end = start + dur;
            out[i] = (start, end);
            last[s] = end;
            engine[kind] = end;
            if s == 0 {
                default_end = Some(end);
            }
            if !self.pinned && kind != 1 {
                host = end;
            }
        }
        out
    }

    pub fn total(&self) -> f64 {
        self.schedule().iter().fold(0.0, |a, &(_, e)| a.max(e))
    }

    fn one_stream(&self) -> f64 {
        Self {
            mode: 0,
            pinned: true,
            kernel: self.kernel,
        }
        .total()
    }

    pub fn saved(&self) -> f64 {
        self.one_stream() - self.total()
    }
}

/// A kernel time on its half-millisecond steps, 0.5 to 12.
fn half(v: f64) -> f64 {
    if v.is_nan() {
        return 1.0;
    }
    ((v * 2.0).round() / 2.0).clamp(0.5, 12.0)
}

impl Figure for Streams {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, x1) = (92.0, 392.0);
        let sc = (x1 - x0) / 50.0;
        let sched = self.schedule();
        svg.text((8.0, 16.0), "lf-small lf-bold", MODES[self.mode].0);
        let lanes = ["copy in", "kernels", "copy out"];
        for (r, name) in lanes.iter().enumerate() {
            let y = 30.0 + 40.0 * r as f64;
            svg.text((8.0, y + 19.0), "lf-small", name);
            svg.rect((x0, y, x1 - x0, 28.0), 0.0, "lf-box");
        }
        for (i, &(s, e)) in sched.iter().enumerate() {
            let (batch, kind) = (i / 3, i % 3);
            let y = 30.0 + 40.0 * kind as f64;
            let x = x0 + s * sc;
            let w = (e - s) * sc;
            svg.rect(
                (x, y + 2.0, w.max(1.0), 24.0),
                2.0,
                if batch == 0 { "lf-c1" } else { "lf-c2" },
            );
            if w >= 26.0 {
                svg.text(
                    (x + w / 2.0, y + 19.0),
                    "lf-mid lf-small",
                    &format!("{} {}", OPS[kind], batch + 1),
                );
            }
        }
        for ms in [0.0, 10.0, 20.0, 30.0, 40.0, 50.0] {
            let x = x0 + ms * sc;
            svg.line((x, 150.0), (x, 154.0), "lf-line");
            svg.text(
                (x, 168.0),
                if ms >= 50.0 {
                    "lf-end lf-small lf-muted"
                } else {
                    "lf-mid lf-small lf-muted"
                },
                &format!("{ms:.0} ms"),
            );
        }
        let one = self.one_stream();
        svg.text((8.0, 196.0), "lf-small", "one stream");
        svg.rect((x0, 184.0, one * sc, 16.0), 2.0, "lf-soft");
        svg.text((8.0, 220.0), "lf-small", "this set-up");
        svg.rect((x0, 208.0, self.total() * sc, 16.0), 2.0, "lf-on");
        svg.text(
            (8.0, 252.0),
            "lf-small",
            &format!(
                "kernel {} ms, copies 5 ms each, {} host memory",
                tidy(self.kernel, 1),
                if self.pinned { "pinned" } else { "pageable" }
            ),
        );
        svg.text(
            (8.0, 276.0),
            "lf-small lf-bold",
            &format!(
                "{} ms against {} ms on one stream: {} ms saved",
                tidy(self.total(), 2),
                tidy(one, 2),
                tidy(self.saved(), 2)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "mode",
                "Streams",
                &[MODES[0].0, MODES[1].0, MODES[2].0],
                self.mode,
            ),
            slider(
                "kernel",
                "Kernel",
                (0.5, 12.0, 0.5),
                self.kernel,
                format!("{} ms", tidy(self.kernel, 1)),
            ),
            toggle("pinned", "Pinned host memory", self.pinned),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("mode") {
            self.mode = k.min(2);
        }
        if let Some(v) = action.set("kernel") {
            self.kernel = half(v);
        }
        if action.pressed() == Some("pinned") {
            self.pinned = !self.pinned;
        }
    }

    fn readout(&self) -> String {
        let s = self.schedule();
        let list: Vec<String> = (0..6)
            .map(|i| {
                format!(
                    "{} {} from {} to {} ms",
                    OPS[i % 3],
                    i / 3 + 1,
                    tidy(s[i].0, 2),
                    tidy(s[i].1, 2)
                )
            })
            .collect();
        format!(
            "With {}, {} host memory and a {} ms kernel: {}; the two batches take {} ms against {} ms on one stream, {} ms saved.",
            MODES[self.mode].0,
            if self.pinned { "pinned" } else { "pageable" },
            tidy(self.kernel, 1),
            list.join(", "),
            tidy(self.total(), 2),
            tidy(self.one_stream(), 2),
            tidy(self.saved(), 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "mode" => want == MODES[self.mode].1,
            "pinned" => flag(want, self.pinned),
            "kernel" => is(want, self.kernel),
            "saved" => is(want, self.saved()),
            _ => false,
        })
    }
}

// One training step, timed by a wall clock.

/// A line of the step: its key, its code, the host's launching time and
/// the GPU's work in ms, and whether it reads a value.
struct Line {
    key: &'static str,
    code: &'static str,
    host: f64,
    gpu: f64,
    reads: bool,
}

const LINES: [Line; 8] = [
    Line {
        key: "copy",
        code: "x = xb.to(\"cuda\", non_blocking=True)",
        host: 0.1,
        gpu: 5.0,
        reads: false,
    },
    Line {
        key: "model",
        code: "y = model(x)",
        host: 3.0,
        gpu: 20.0,
        reads: false,
    },
    Line {
        key: "acc",
        code: "acc = (y.argmax(1) == t).sum().item()",
        host: 0.3,
        gpu: 0.2,
        reads: true,
    },
    Line {
        key: "loss",
        code: "loss = F.cross_entropy(y, t)",
        host: 0.3,
        gpu: 1.0,
        reads: false,
    },
    Line {
        key: "backward",
        code: "loss.backward()",
        host: 4.0,
        gpu: 40.0,
        reads: false,
    },
    Line {
        key: "step",
        code: "opt.step()",
        host: 2.0,
        gpu: 6.0,
        reads: false,
    },
    Line {
        key: "item",
        code: "total += loss.item()",
        host: 0.1,
        gpu: 0.0,
        reads: true,
    },
    Line {
        key: "detach",
        code: "total += loss.detach()",
        host: 0.1,
        gpu: 0.0,
        reads: false,
    },
];

/// A line's place in a run.
#[derive(Clone, Debug)]
pub struct Row {
    pub line: usize,
    /// What a wall clock around the line says, ms.
    pub timer: f64,
    /// The GPU work it queued, ms.
    pub gpu: f64,
    /// When its GPU work ends.
    pub gpu_end: f64,
    /// When the host is past it.
    pub host_end: f64,
}

/// One step of a training loop.
#[derive(Clone, Debug)]
pub struct Timer {
    pinned: bool,
    acc: bool,
    read: bool,
    blame: Option<usize>,
}

impl Timer {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            pinned: spec.number("pinned", 1.0) > 0.5,
            acc: spec.number("acc", 0.0) > 0.5,
            read: spec.number("read", 1.0) > 0.5,
            blame: None,
        }
    }

    fn lines(&self) -> Vec<usize> {
        let mut v = vec![0, 1];
        if self.acc {
            v.push(2);
        }
        v.extend([3, 4, 5]);
        v.push(if self.read { 6 } else { 7 });
        v
    }

    pub fn rows(&self) -> Vec<Row> {
        let (mut host, mut gpu_free) = (0.0f64, 0.0f64);
        let mut out = Vec::new();
        for i in self.lines() {
            let l = &LINES[i];
            let start = host;
            let launched = host + l.host;
            let gs = launched.max(gpu_free);
            let ge = gs + l.gpu;
            gpu_free = ge;
            host = launched;
            if l.reads || (i == 0 && !self.pinned) {
                host = host.max(ge);
            }
            out.push(Row {
                line: i,
                timer: host - start,
                gpu: l.gpu,
                gpu_end: ge,
                host_end: host,
            });
        }
        out
    }

    /// The GPU work queued and unfinished when row `r` starts, ms.
    pub fn queued_at(&self, r: usize) -> f64 {
        let rows = self.rows();
        let start = if r == 0 { 0.0 } else { rows[r - 1].host_end };
        rows[..r]
            .iter()
            .map(|row| {
                let s = row.gpu_end - row.gpu;
                (row.gpu_end - s.max(start)).max(0.0)
            })
            .sum()
    }

    /// The step's wall time, until both host and GPU are done, ms.
    pub fn step(&self) -> f64 {
        let rows = self.rows();
        let last = &rows[rows.len() - 1];
        let gpu = rows.iter().fold(0.0f64, |a, r| a.max(r.gpu_end));
        last.host_end.max(gpu)
    }

    fn idle(&self) -> f64 {
        self.step() - self.rows().iter().map(|r| r.gpu).sum::<f64>()
    }

    /// The row the timer charges most.
    fn heaviest(&self) -> usize {
        let rows = self.rows();
        let mut best = 0;
        for (r, row) in rows.iter().enumerate() {
            if row.timer > rows[best].timer + 1e-9 {
                best = r;
            }
        }
        rows[best].line
    }

    fn host_done(&self) -> f64 {
        let rows = self.rows();
        rows[rows.len() - 1].host_end
    }
}

impl Figure for Timer {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 18.0), "lf-small lf-bold", "line");
        svg.text((318.0, 18.0), "lf-end lf-small lf-bold", "timer");
        svg.text((392.0, 18.0), "lf-end lf-small lf-bold", "GPU work");
        let rows = self.rows();
        let heavy = self.heaviest();
        for (r, row) in rows.iter().enumerate() {
            let l = &LINES[row.line];
            let y = 28.0 + 30.0 * r as f64;
            let chosen = self.blame == Some(row.line);
            let label = format!("{}: the timer says {} ms", l.code, tidy(row.timer, 1));
            svg.hit(&format!("line:{}", l.key), &label, |s| {
                s.rect(
                    (4.0, y, 392.0, 26.0),
                    4.0,
                    if chosen { "lf-bit lf-chosen" } else { "lf-bit" },
                );
                s.text((10.0, y + 17.0), "lf-small lf-mono", l.code);
                s.text(
                    (318.0, y + 17.0),
                    if row.line == heavy {
                        "lf-end lf-small lf-bold lf-bad"
                    } else {
                        "lf-end lf-small"
                    },
                    &format!("{} ms", tidy(row.timer, 1)),
                );
                s.text(
                    (392.0, y + 17.0),
                    "lf-end lf-small lf-muted",
                    &format!("{} ms", tidy(row.gpu, 1)),
                );
            });
        }
        let y = 28.0 + 30.0 * rows.len() as f64 + 20.0;
        svg.text(
            (8.0, y),
            "lf-small",
            &format!(
                "step {} ms; the GPU idles {} ms of it",
                tidy(self.step(), 1),
                tidy(self.idle(), 1)
            ),
        );
        let behind = self.step() - self.host_done();
        svg.text(
            (8.0, y + 22.0),
            "lf-small",
            &if behind > 1e-9 {
                format!(
                    "the host is done first: the GPU works {} ms more",
                    tidy(behind, 1)
                )
            } else {
                "the host ends the step waiting for the GPU".to_owned()
            },
        );
        if let Some(b) = self.blame {
            let right = b == heavy;
            svg.text(
                (8.0, y + 44.0),
                if right {
                    "lf-small lf-bold lf-good"
                } else {
                    "lf-small lf-bold lf-bad"
                },
                if right {
                    "yes: that line pays for the queued work"
                } else {
                    "no: another line is charged more"
                },
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("pinned", "Batch in pinned memory", self.pinned),
            toggle("acc", "Accuracy on the host each step", self.acc),
            toggle("read", "Read the loss each step", self.read),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("pinned") => {
                self.pinned = !self.pinned;
                self.blame = None;
            }
            Some("acc") => {
                self.acc = !self.acc;
                self.blame = None;
            }
            Some("read") => {
                self.read = !self.read;
                self.blame = None;
            }
            _ => {}
        }
        if let Some(key) = action.hit("line:")
            && let Some(i) = LINES.iter().position(|l| l.key == key)
            && self.lines().contains(&i)
        {
            self.blame = Some(i);
        }
    }

    fn readout(&self) -> String {
        let rows = self.rows();
        let list: Vec<String> = rows
            .iter()
            .map(|r| {
                format!(
                    "{} timed at {} ms for {} ms of GPU work",
                    LINES[r.line].code,
                    tidy(r.timer, 1),
                    tidy(r.gpu, 1)
                )
            })
            .collect();
        let blame = match self.blame {
            None => "No line pressed yet".to_owned(),
            Some(b) if b == self.heaviest() => {
                format!(
                    "You pressed {}, which the timer charges most",
                    LINES[b].code
                )
            }
            Some(b) => format!(
                "You pressed {}, but the timer charges {} more",
                LINES[b].code,
                LINES[self.heaviest()].code
            ),
        };
        format!(
            "{}. The step takes {} ms and the GPU idles {} ms of it. {}.",
            list.join("; "),
            tidy(self.step(), 1),
            tidy(self.idle(), 1),
            blame,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "blame" => self
                .blame
                .is_some_and(|b| LINES[b].key == want && b == self.heaviest()),
            "pinned" => flag(want, self.pinned),
            "acc" => flag(want, self.acc),
            "read" => flag(want, self.read),
            _ => false,
        })
    }
}

// A step's budget.

/// An image of 3 × 224 × 224 `float32`, in bytes.
const SAMPLE: f64 = 602_112.0;
/// A copy's fixed cost, ms; the kernels' fixed and per-image time, ms; and
/// the GPU's wait after a round trip, ms.
const FIXED: f64 = 0.01;
const K_FIXED: f64 = 2.0;
const K_IMAGE: f64 = 0.05;
const GAP: f64 = 0.5;
/// The links, GB/s.
const LINKS: [(&str, f64, &str); 3] = [
    ("laptopone 6.68 GB/s", LAPTOP_MEASURED, "laptop"),
    ("PCIe 4.0 ×16", 31.5, "pcie4"),
    ("PCIe 5.0 ×16", 63.0, "pcie5"),
];

/// A training step's budget.
#[derive(Clone, Debug)]
pub struct Budget {
    batch: u32,
    link: usize,
    overlap: bool,
    trips: u32,
}

impl Budget {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            batch: even(spec.number("batch", 64.0)),
            link: stop(spec.number("link", 1.0), 0, 2) as usize,
            overlap: spec.number("overlap", 1.0) > 0.5,
            trips: stop(spec.number("trips", 0.0), 0, 4),
        }
    }

    fn at(batch: u32, link: usize, overlap: bool, trips: u32) -> Self {
        Self {
            batch,
            link,
            overlap,
            trips,
        }
    }

    /// The copy in, ms.
    pub fn copy(&self) -> f64 {
        FIXED + f64::from(self.batch) * SAMPLE / (LINKS[self.link].1 * 1e9) * 1e3
    }

    pub fn kernel(&self) -> f64 {
        K_FIXED + K_IMAGE * f64::from(self.batch)
    }

    fn trips_ms(&self) -> f64 {
        f64::from(self.trips) * (FIXED + GAP)
    }

    pub fn step(&self) -> f64 {
        let compute = self.kernel() + self.trips_ms();
        if self.overlap {
            self.copy().max(compute)
        } else {
            self.copy() + compute
        }
    }

    /// The share of the step in which the GPU is not computing.
    pub fn share(&self) -> f64 {
        (self.step() - self.kernel()) / self.step()
    }

    fn rate(&self) -> f64 {
        f64::from(self.batch) / self.step() * 1e3
    }

    fn binds(&self) -> bool {
        self.copy() > self.kernel() + self.trips_ms()
    }

    /// The smallest batch at which the link binds, if any up to 512.
    pub fn smallest_binding(link: usize, overlap: bool, trips: u32) -> u32 {
        (4..=256)
            .map(|b| b * 2)
            .find(|&b| Self::at(b, link, overlap, trips).binds())
            .unwrap_or(0)
    }

    /// The smallest batch with a share under 5%, if any up to 512.
    pub fn smallest_under5(link: usize, overlap: bool, trips: u32) -> u32 {
        (4..=256)
            .map(|b| b * 2)
            .find(|&b| Self::at(b, link, overlap, trips).share() < 0.05)
            .unwrap_or(0)
    }
}

/// A batch size on its even steps, 8 to 512.
fn even(v: f64) -> u32 {
    if v.is_nan() {
        return 64;
    }
    ((v / 2.0).round() * 2.0).clamp(8.0, 512.0) as u32
}

impl Figure for Budget {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, x1) = (70.0, 392.0);
        let span = self.step().max(self.copy());
        let sc = (x1 - x0) / span;
        svg.text((8.0, 16.0), "lf-small lf-bold", "one step");
        svg.text((8.0, 42.0), "lf-small", "link");
        svg.rect((x0, 28.0, self.copy() * sc, 20.0), 2.0, "lf-c1");
        svg.text((8.0, 72.0), "lf-small", "GPU");
        let mut x = x0;
        if !self.overlap {
            let w = self.copy() * sc;
            svg.rect((x, 58.0, w, 20.0), 2.0, "lf-soft");
            x += w;
        }
        let kw = self.kernel() * sc;
        svg.rect((x, 58.0, kw, 20.0), 2.0, "lf-c2");
        x += kw;
        if self.trips > 0 {
            let w = self.trips_ms() * sc;
            svg.rect((x, 58.0, w.max(1.0), 20.0), 2.0, "lf-c3");
            x += w;
        }
        if self.overlap && self.binds() {
            svg.rect(
                (x, 58.0, (x0 + span * sc - x).max(0.0), 20.0),
                2.0,
                "lf-soft",
            );
        }
        for (i, (class, name)) in [
            ("lf-c1", "copy in"),
            ("lf-c2", "kernels"),
            ("lf-c3", "round trips"),
            ("lf-soft", "waits"),
        ]
        .iter()
        .enumerate()
        {
            let lx = 8.0 + 98.0 * i as f64;
            svg.rect((lx, 88.0, 12.0, 12.0), 2.0, class);
            svg.text((lx + 17.0, 99.0), "lf-small", name);
        }
        // Throughput against batch size.
        let (px0, px1, py0, py1) = (70.0, 392.0, 124.0, 234.0);
        svg.rect((px0, py0, px1 - px0, py1 - py0), 0.0, "lf-box");
        let pts: Vec<(u32, f64)> = (4..=256)
            .map(|b| {
                let b = b * 2;
                (b, Self::at(b, self.link, self.overlap, self.trips).rate())
            })
            .collect();
        let top = pts.iter().fold(1.0f64, |a, &(_, r)| a.max(r)) * 1.1;
        let bx = |b: f64| px0 + (px1 - px0) * (b - 8.0) / 504.0;
        let ry = |r: f64| py1 - (py1 - py0) * r / top;
        let mut d = String::new();
        for (i, &(b, r)) in pts.iter().enumerate() {
            let _ = write!(
                d,
                "{}{:.1} {:.1} ",
                if i == 0 { "M" } else { "L" },
                bx(f64::from(b)),
                ry(r)
            );
        }
        svg.path(&d, "lf-none lf-accent-line");
        svg.circle((bx(f64::from(self.batch)), ry(self.rate())), 4.5, "lf-dot");
        svg.text(
            (px0 - 4.0, py0 + 10.0),
            "lf-end lf-small lf-muted",
            &grouped(top.round() as u128),
        );
        svg.text((px0 - 4.0, py1), "lf-end lf-small lf-muted", "0");
        svg.text((px0, py1 + 16.0), "lf-small lf-muted", "8");
        svg.text((px1, py1 + 16.0), "lf-end lf-small lf-muted", "512 images");
        svg.text(
            ((px0 + px1) / 2.0, py1 + 16.0),
            "lf-mid lf-small lf-muted",
            "images a second",
        );
        svg.text(
            (8.0, 276.0),
            "lf-small",
            &format!(
                "copy {} ms, kernels {} ms, round trips {} ms: step {} ms",
                tidy(self.copy(), 2),
                tidy(self.kernel(), 2),
                tidy(self.trips_ms(), 2),
                tidy(self.step(), 2)
            ),
        );
        svg.text(
            (8.0, 298.0),
            "lf-small",
            &format!(
                "{} images a second; transfers take {} of the step",
                grouped(self.rate().round() as u128),
                pct(self.share())
            ),
        );
        svg.text(
            (8.0, 320.0),
            if self.binds() && self.overlap {
                "lf-small lf-bold lf-bad"
            } else {
                "lf-small lf-bold"
            },
            if !self.overlap {
                "no overlap: the link and the GPU take turns"
            } else if self.binds() {
                "the link binds: the GPU waits for the next batch"
            } else {
                "the GPU binds: the copy hides behind the kernels"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "batch",
                "Batch",
                (8.0, 512.0, 2.0),
                f64::from(self.batch),
                format!("{} images", self.batch),
            ),
            pick(
                "link",
                "Link",
                &[LINKS[0].0, LINKS[1].0, LINKS[2].0],
                self.link,
            ),
            toggle("overlap", "Overlap copy and compute", self.overlap),
            slider(
                "trips",
                "Round trips a step",
                (0.0, 4.0, 1.0),
                f64::from(self.trips),
                self.trips.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("batch") {
            self.batch = even(v);
        }
        if let Some(k) = action.picked("link") {
            self.link = k.min(2);
        }
        if action.pressed() == Some("overlap") {
            self.overlap = !self.overlap;
        }
        if let Some(v) = action.set("trips") {
            self.trips = stop(v, 0, 4);
        }
    }

    fn readout(&self) -> String {
        format!(
            "A batch of {} images over {}, {}, with {} round trips: the copy takes {} ms, the kernels {} ms and the round trips {} ms, so a step takes {} ms, {} images a second, and transfers take {} of the step; {}.",
            self.batch,
            LINKS[self.link].0,
            if self.overlap {
                "copy overlapped with compute"
            } else {
                "copy and compute in turn"
            },
            self.trips,
            tidy(self.copy(), 2),
            tidy(self.kernel(), 2),
            tidy(self.trips_ms(), 2),
            tidy(self.step(), 2),
            grouped(self.rate().round() as u128),
            pct(self.share()),
            if self.binds() {
                "the copy is longer than the computing"
            } else {
                "the computing is longer than the copy"
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "under5" => flag(want, self.share() < 0.05),
            "binds" => flag(want, self.binds()),
            "link" => want == LINKS[self.link].2,
            "overlap" => flag(want, self.overlap),
            "batch" => is(want, f64::from(self.batch)),
            "trips" => is(want, f64::from(self.trips)),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_lesson_holds_together() {
        let lesson = transfers();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 5);
        let figures: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(figures.len(), 4);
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
        }
        for step in steps {
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("xfer-"), "{}", spec.id);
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
        assert!((number(".ceiling") - 7.88).abs() < 1e-9);
        assert!((number(".staged") - 23.0).abs() < 1e-9);
        assert!((number(".bind") - 50.0).abs() < 1e-9);
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains('—'), "an em dash");
        assert!(!all.contains("NaN") && !all.contains("inf "));
        assert!(!all.contains("{XFER") && !all.contains("{LINK"));
        for run in [
            LINK_RUN, SYSFS_RUN, LOCK_RUN, PINLCK_RUN, XFER_RUN, COPY_RUN, NB_RUN, READS_RUN,
            LOADER_RUN, XFER_CU, COPY_PY,
        ] {
            assert!(all.contains(run), "{}", &run[..40]);
        }
        assert!(all.contains("Next: Writing and launching a kernel."));
        // Nothing private about the laptop.
        assert!(!all.contains("100.") && !all.contains("bobby") && !all.contains("/home/"));
        assert!(!all.contains("thinkpad") && !all.contains("acer"));
        assert!(
            matches!(steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
    }

    #[test]
    fn the_numbers_of_the_text() {
        // PCIe 3.0 ×8 and ×16, by Linux's reduction.
        assert!((link_gbs(8.0, 8.0) - 7.8769).abs() < 1e-4);
        assert!((link_gbs(16.0, 8.0) - 15.754).abs() < 1e-3);
        assert!((link_gbs(16.0, 16.0) - 31.508).abs() < 1e-3);
        // The batch and the SAXPY over laptopone's ceiling.
        let c = link_gbs(8.0, 8.0) * 1e9;
        assert!((BATCH_IMAGES * IMAGE_BYTES - 154_140_672.0).abs() < 0.5);
        assert!((BATCH_IMAGES * IMAGE_BYTES / c * 1e3 - 19.57).abs() < 0.01);
        assert!((SAXPY_BYTES / c * 1e3 - 152.3).abs() < 0.1);
        // The measured share of the ceiling.
        assert!((LAPTOP_MEASURED / link_gbs(8.0, 8.0) - 0.848).abs() < 0.001);
        assert!(XFER_RUN.contains("6.68 GB/s") && COPY_RUN.contains("6.68 GB/s"));
        // Small copies against one: 8.5 µs each, thirteen times.
        assert!((8.681_f64 / 1024.0 * 1e3 - 8.48).abs() < 0.01);
        assert!((8.681f64 / 0.645).round() == 13.0);
        // The staged estimate.
        assert!((STAGED.0 + STAGED.1 / STAGED.2 - 23.0).abs() < 1e-12);
        // An image in float32.
        assert!((IMAGE_BYTES - SAMPLE).abs() < 1e-9);
    }

    #[test]
    fn the_path_goals_are_reachable() {
        let mut p = Path::new(&fig("xfer-path"));
        let plan = p.plan();
        // Pageable: staged one tick ahead, two ticks a chunk on the link.
        assert_eq!(plan.ret, 14);
        assert_eq!(plan.end, 17);
        assert_eq!(plan.stage.len(), 8);
        assert!(!p.reached("done=1&blocked=0") && !p.reached("call=memcpy&early=1"));
        for _ in 0..14 {
            p.act(&press("step"));
        }
        assert!(p.reached("call=memcpy&early=1"), "{}", p.readout());
        assert!(p.readout().contains("returned at tick 14"));
        for _ in 0..10 {
            p.act(&press("step"));
        }
        assert!(p.reached("done=1&staged=8") && !p.reached("early=1"));
        assert_eq!(p.t, 17);
        assert!(p.draw().contains("a second time"));
        // Pinned with cudaMemcpy: synchronous, never early.
        p.act(&choose("buffer", 1));
        assert_eq!(p.t, 0);
        for _ in 0..16 {
            assert!(!p.reached("early=1"));
            p.act(&press("step"));
        }
        assert!(p.reached("done=1&blocked=16"));
        // Pinned and async: all ticks free.
        p.act(&choose("call", 1));
        for _ in 0..16 {
            p.act(&press("step"));
        }
        assert!(p.reached("done=1&blocked=0"), "{}", p.readout());
        assert!(p.draw().contains("none: the engine"));
        // Pageable and async: as the synchronous copy.
        p.act(&choose("buffer", 0));
        assert_eq!(p.plan(), Path::new(&fig("xfer-path")).plan());
        p.act(&press("reset"));
        assert_eq!(p.t, 0);
    }

    #[test]
    fn the_stream_rules_hold() {
        let one = Streams::new(&fig("xfer-streams"));
        assert!((one.total() - 22.0).abs() < 1e-9 && one.saved().abs() < 1e-9);
        let mut s = Streams::new(&fig("xfer-streams").set("mode", 1));
        assert!((s.total() - 16.0).abs() < 1e-9 && (s.saved() - 6.0).abs() < 1e-9);
        let goal = "mode=two&pinned=1&kernel=5&saved=10";
        assert!(!s.reached(goal));
        s.act(&set("kernel", 4.5));
        assert!((s.saved() - 9.5).abs() < 1e-9);
        s.act(&set("kernel", 5.0));
        assert!(s.reached(goal), "{}", s.readout());
        s.act(&set("kernel", 8.0));
        assert!((s.saved() - 10.0).abs() < 1e-9 && !s.reached(goal));
        // The default stream serialises.
        s.act(&set("kernel", 1.0));
        s.act(&choose("mode", 2));
        assert!(s.saved().abs() < 1e-9, "{}", s.readout());
        // Pageable memory serialises too.
        s.act(&choose("mode", 1));
        s.act(&press("pinned"));
        assert!(s.saved().abs() < 1e-9 && s.reached("pinned=0"));
        // The program's kernel: 21.72 against 15.86 in the model.
        assert!((Streams::with_kernel(0, 0.86).total() - 21.72).abs() < 1e-9);
        assert!((Streams::with_kernel(1, 0.86).total() - 15.86).abs() < 1e-9);
        assert!(s.draw().contains("saved"));
    }

    #[test]
    fn the_sync_goal_is_reachable() {
        let mut s = Timer::new(&fig("xfer-sync"));
        let goal = "blame=item&pinned=1&acc=0&read=1";
        assert!(!s.reached(goal));
        let rows = s.rows();
        assert_eq!(rows.len(), 6);
        let item = rows.last().unwrap();
        assert!((item.timer - 62.7).abs() < 1e-9, "{}", item.timer);
        assert!((s.step() - 72.1).abs() < 1e-9);
        assert!((s.queued_at(5) - 62.7).abs() < 1e-9);
        assert!((rows[1].timer - 3.0).abs() < 1e-9);
        s.act(&hit("line:model"));
        assert!(!s.reached(goal));
        assert!(s.draw().contains("another line"));
        s.act(&hit("line:item"));
        assert!(s.reached(goal), "{}", s.readout());
        // The accuracy line makes the step longer and takes part of the bill.
        s.act(&press("acc"));
        assert!(s.blame.is_none());
        assert!((s.step() - 75.6).abs() < 1e-9, "{}", s.step());
        let acc = &s.rows()[2];
        assert!((acc.timer - 22.2).abs() < 1e-9, "{}", acc.timer);
        // Not reading the loss: no line waits, and the GPU runs on.
        s.act(&press("acc"));
        s.act(&press("read"));
        assert!(s.rows().iter().all(|r| r.timer < 5.0));
        assert!(s.draw().contains("the GPU works"));
        // A pageable batch holds the host for the copy.
        let mut p = Timer::new(&fig("xfer-sync").set("pinned", 0));
        assert!((p.rows()[0].timer - 5.1).abs() < 1e-9);
        p.act(&hit("line:none"));
        assert!(p.blame.is_none());
    }

    #[test]
    fn the_budget_goals_are_reachable() {
        let mut b = Budget::new(&fig("xfer-budget").set("trips", 1));
        assert!(!b.reached("under5=1"));
        assert!((b.share() - 0.51 / b.step()).abs() < 1e-12);
        assert!((b.share() - 0.0893).abs() < 0.001, "{}", b.share());
        b.act(&set("trips", 0.0));
        assert!(b.reached("under5=1"), "{}", b.readout());
        // Or a larger batch.
        assert_eq!(Budget::smallest_under5(1, true, 1), 154);
        // Overlap off: the copy is in the step.
        b.act(&press("overlap"));
        assert!(!b.reached("under5=1"));
        // On laptopone's link the copy binds from 50 images.
        assert_eq!(Budget::smallest_binding(0, true, 0), 50);
        let mut l = Budget::new(&fig("xfer-budget").set("link", 0).set("trips", 0));
        assert!(l.reached("binds=1"));
        l.act(&set("batch", 48.0));
        assert!(!l.reached("binds=1"));
        l.act(&set("batch", 50.0));
        assert!(l.reached("binds=1&link=laptop&batch=50"), "{}", l.readout());
        assert!(l.draw().contains("the link binds"));
        // Never on PCIe 4.0.
        assert_eq!(Budget::smallest_binding(1, true, 0), 0);
        // Laptopone with overlap off never gets under 5%.
        assert_eq!(Budget::smallest_under5(0, false, 0), 0);
        l.act(&choose("link", 2));
        l.act(&set("batch", 513.0));
        assert_eq!(l.batch, 512);
    }

    #[test]
    fn figures_are_found_by_id() {
        for id in ["xfer-path", "xfer-streams", "xfer-sync", "xfer-budget"] {
            let f = figure(&fig(id)).unwrap();
            assert!(!f.draw().is_empty() && f.readout().ends_with('.'), "{id}");
        }
        assert!(figure(&fig("xfer-none")).is_none());
    }
}
