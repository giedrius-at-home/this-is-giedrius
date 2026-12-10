//! Lesson 7: profiling a GPU program.
//!
//! Its figures: a host clock and CUDA events placed around three
//! asynchronous launches, with the reading each gives by the runtime's
//! rules; kernels of a length and a gap on some of a GPU's 20 SMs, with the
//! utilisation `nvidia-smi` defines against the share of the GPU used; one
//! step of three programs on a time line in the manner of Nsight Systems,
//! each to be given its cause; and a slow training step with three faults,
//! found by choosing which tool to run next.
//!
//! The course's CUDA release is 13.2. Sources, all read on 10 December
//! 2026: the documentation installed with the tools on laptopone, Nsight
//! Compute 2026.1.1 (Profiling Guide: sets and sections, overhead and
//! replay, clock and cache control, serialisation and its lock files, the
//! roofline, memory tables, source metrics, the FAQ; the CLI documentation:
//! options, pages) and Nsight Systems 2026.3.2 (User Guide: CLI
//! profile, stats and analyze options, the example stats commands, Basic
//! CUDA trace, the paranoid-level table), `nvidia-smi --help-query-gpu` and
//! `nvidia-smi dmon -h` of driver 595.112.07; the CUDA Runtime API v13.2
//! (Event Management, page last updated 6 March 2026); the CUDA C++ Best
//! Practices Guide v13.2 (4.1, 9.1, 9.1.1, 9.1.2, 11.1.1); NVIDIA's page on
//! ERR_NVGPUCTRPERM; PyTorch 2.15: the `torch.profiler`, `torch.backends`
//! and Reproducibility pages, and the installed wheel's
//! `torch/autograd/profiler_util.py` and `torch/cuda/memory.py`; LUMI's
//! pages on LUMI-G and on profiling; Slurm's `slurm.conf`, `gres.conf` and
//! TRES pages (26.11 on the site that day). SURF's wiki answered 401 and was
//! not read.
//!
//! Run for the lesson on laptopone (RTX 3050 Ti Laptop GPU, driver
//! 595.112.07, CUDA 13.2 Update 2, `nvcc -O2 -arch=sm_86 -lineinfo`; Nsight
//! Compute 2026.1.1 under `sudo`, Nsight Systems 2026.3.2 without; PyTorch
//! 2.15.0+cu132): `prof.cu` under `ncu` five times, `step.cu` under `nsys`
//! and alone, `torchprof.py`, and `nvidia-smi` beside `prof.cu`.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![profiling()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "prof-timer" => Box::new(Timer::new(spec)),
        "prof-util" => Box::new(Util::new(spec)),
        "prof-timeline" => Box::new(Timeline::new(spec)),
        "prof-method" => Box::new(Method::new(spec)),
        _ => return None,
    })
}

/// `prof.cu`, as run on laptopone.
const PROF_CU: &str = r###"// prof.cu: kernels of slow.cu, each launched once, to be read by a profiler.
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>
#include <cuda_runtime.h>

#define CHECK(call) do { cudaError_t e = (call); if (e != cudaSuccess) { \
    std::fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, cudaGetErrorString(e)); std::exit(1); } } while (0)

__global__ void gather(const float* in, float* out, int n, int stride)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) out[i] = in[size_t(i) * stride];
}

__global__ void scatter(const float* in, float* out, int n)     // n a power of two
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    unsigned j = (unsigned(i) * 2654435761u) & unsigned(n - 1);
    if (i < n) out[i] = in[j];
}

struct __align__(32) Particle { float x, y, z, vx, vy, vz, m, q; };

__global__ void moveAos(Particle* p, int n, float dt)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) p[i].x += p[i].vx * dt;
}

__global__ void moveSoa(float* x, const float* vx, int n, float dt)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) x[i] += vx[i] * dt;
}

__global__ void saxpy(int n, float a, const float* x, float* y)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) y[i] = a * x[i] + y[i];
}

__global__ void saxpyHeld(int n, float a, const float* x, float* y)
{
    extern __shared__ float held[];
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) y[i] = a * x[i] + y[i];
    if (n < 0) held[threadIdx.x] = 0.0f;
}

__global__ void branchy(const float* x, float* y, int n, float t)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i >= n) return;
    float a = x[i];
    if (a >= t) {
        for (int k = 0; k < 64; ++k) a = a * a * 0.5f + 0.25f;
    } else {
        for (int k = 0; k < 64; ++k) a = sqrtf(a + 1.0f);
    }
    y[i] = a;
}

#define TILE 32
template <int PAD>
__global__ void transposeTiled(const float* a, float* b, int n)
{
    __shared__ float tile[TILE][TILE + PAD];
    int x = blockIdx.x * TILE + threadIdx.x, y = blockIdx.y * TILE + threadIdx.y;
    tile[threadIdx.y][threadIdx.x] = a[y * n + x];
    __syncthreads();
    x = blockIdx.y * TILE + threadIdx.x;
    y = blockIdx.x * TILE + threadIdx.y;
    b[y * n + x] = tile[threadIdx.x][threadIdx.y];
}

// One block of one warp that spins for `cycles` clocks: a kernel that keeps 1 SM of 20 busy.
__global__ void spin(long long cycles)
{
    long long t0 = clock64();
    while (clock64() - t0 < cycles) { }
}

static float* dev(size_t count, float value)
{
    float* p;
    CHECK(cudaMalloc(&p, count * sizeof(float)));
    std::vector<float> h(count, value);
    CHECK(cudaMemcpy(p, h.data(), count * sizeof(float), cudaMemcpyHostToDevice));
    return p;
}

int main(int argc, char** argv)
{
    const char* part = argc > 1 ? argv[1] : "";
    const int n = 1 << 22, th = 256, bl = n / th;
    if (!std::strcmp(part, "coal")) {                 // stride 1, stride 8, scattered
        float* in = dev(size_t(n) * 8, 1.0f);
        float* out = dev(n, 0.0f);
        gather<<<bl, th>>>(in, out, n, 1);
        gather<<<bl, th>>>(in, out, n, 8);
        scatter<<<bl, th>>>(in, out, n);
    } else if (!std::strcmp(part, "layout")) {        // array of structures, structure of arrays
        Particle* p;
        CHECK(cudaMalloc(&p, n * sizeof(Particle)));
        CHECK(cudaMemset(p, 0, n * sizeof(Particle)));
        float* x = dev(n, 0.0f);
        float* vx = dev(n, 1.0f);
        moveAos<<<bl, th>>>(p, n, 0.001f);
        moveSoa<<<bl, th>>>(x, vx, n, 0.001f);
    } else if (!std::strcmp(part, "occ")) {           // full occupancy, then 96 KB held a block
        const int m = 1 << 24;
        float* x = dev(m, 1.0f);
        float* y = dev(m, 2.0f);
        CHECK(cudaFuncSetAttribute(saxpyHeld, cudaFuncAttributeMaxDynamicSharedMemorySize, 96 * 1024));
        saxpy<<<m / 256, 256>>>(m, 2.0f, x, y);
        saxpyHeld<<<m / 256, 256, 96 * 1024>>>(m, 2.0f, x, y);
    } else if (!std::strcmp(part, "div")) {           // warps that agree, warps that split
        std::vector<float> sorted(n), mixed(n);
        for (int i = 0; i < n; ++i) { sorted[i] = i < n / 2 ? 0.25f : 0.75f; mixed[i] = (i % 2) ? 0.75f : 0.25f; }
        float *a, *b, *y;
        CHECK(cudaMalloc(&a, n * 4)); CHECK(cudaMalloc(&b, n * 4)); CHECK(cudaMalloc(&y, n * 4));
        CHECK(cudaMemcpy(a, sorted.data(), n * 4, cudaMemcpyHostToDevice));
        CHECK(cudaMemcpy(b, mixed.data(), n * 4, cudaMemcpyHostToDevice));
        branchy<<<bl, th>>>(a, y, n, 0.5f);
        branchy<<<bl, th>>>(b, y, n, 0.5f);
    } else if (!std::strcmp(part, "trans")) {         // the tile [32][32], then [32][33]
        const int m = 4096;
        float* a = dev(size_t(m) * m, 1.0f);
        float* b = dev(size_t(m) * m, 0.0f);
        dim3 block(TILE, TILE), grid(m / TILE, m / TILE);
        transposeTiled<0><<<grid, block>>>(a, b, m);
        transposeTiled<1><<<grid, block>>>(a, b, m);
    } else if (!std::strcmp(part, "util")) {          // 1 warp on 1 SM, back to back, for about 3 s
        for (int k = 0; k < 3000; ++k) spin<<<1, 32>>>(1500000);    // about 1 ms each at 1.5 GHz
    } else if (!std::strcmp(part, "busy")) {          // SAXPY over 2^24 floats, 2000 times: every SM, about 2 s
        const int m = 1 << 24;
        float* x = dev(m, 1.0f);
        float* y = dev(m, 2.0f);
        for (int k = 0; k < 2000; ++k) saxpy<<<m / 256, 256>>>(m, 1e-3f, x, y);
    } else {
        std::printf("usage: prof coal|layout|occ|div|trans|util|busy\n");
        return 1;
    }
    CHECK(cudaGetLastError());
    CHECK(cudaDeviceSynchronize());
    std::printf("%s: done\n", part);
    return 0;
}"###;

/// `step.cu`, as run on laptopone.
const STEP_CU: &str = r###"// step.cu: a loop of 20 "training steps" in two versions, for Nsight Systems.
//   ./step slow : a pageable copy in, 256 small kernels, one number copied back every step
//   ./step fast : pinned memory, an asynchronous copy, one kernel, one number read at the end
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cuda_runtime.h>

#define CHECK(call) do { cudaError_t e = (call); if (e != cudaSuccess) { \
    std::fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, cudaGetErrorString(e)); std::exit(1); } } while (0)

__global__ void saxpy(int n, float a, const float* x, float* y)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) y[i] = a * x[i] + y[i];
}

__global__ void total(int n, const float* y, float* out)         // one block adds y into *out
{
    __shared__ float s[256];
    float sum = 0.0f;
    for (int i = threadIdx.x; i < n; i += 256) sum += y[i];
    s[threadIdx.x] = sum;
    __syncthreads();
    for (int k = 128; k > 0; k /= 2) {
        if (threadIdx.x < k) s[threadIdx.x] += s[threadIdx.x + k];
        __syncthreads();
    }
    if (threadIdx.x == 0) *out += s[0];
}

int main(int argc, char** argv)
{
    const bool fast = argc > 1 && !std::strcmp(argv[1], "fast");
    const int n = 1 << 22, steps = 20, pieces = 256, piece = n / pieces;   // 16 MiB a batch
    float *x, *y, *out, *host;
    CHECK(cudaMalloc(&x, n * 4)); CHECK(cudaMalloc(&y, n * 4)); CHECK(cudaMalloc(&out, 4));
    CHECK(cudaMemset(y, 0, n * 4)); CHECK(cudaMemset(out, 0, 4));
    if (fast) CHECK(cudaMallocHost(&host, n * 4));                 // pinned
    else host = (float*)std::malloc(n * 4);                        // pageable
    for (int i = 0; i < n; ++i) host[i] = 1.0f;
    cudaStream_t st;
    CHECK(cudaStreamCreate(&st));
    float loss = 0.0f;
    cudaEvent_t t0, t1;
    CHECK(cudaEventCreate(&t0)); CHECK(cudaEventCreate(&t1));
    CHECK(cudaDeviceSynchronize());
    CHECK(cudaEventRecord(t0));                                    // default stream: waits for nothing pending
    for (int s = 0; s < steps; ++s) {
        if (fast) {
            CHECK(cudaMemcpyAsync(x, host, n * 4, cudaMemcpyHostToDevice, st));
            saxpy<<<n / 256, 256, 0, st>>>(n, 1e-3f, x, y);
            total<<<1, 256, 0, st>>>(n, y, out);
        } else {
            CHECK(cudaMemcpy(x, host, n * 4, cudaMemcpyHostToDevice));
            for (int p = 0; p < pieces; ++p)
                saxpy<<<piece / 256, 256>>>(piece, 1e-3f, x + p * piece, y + p * piece);
            total<<<1, 256>>>(n, y, out);
            CHECK(cudaMemcpy(&loss, out, 4, cudaMemcpyDeviceToHost));   // "print the loss" every step
        }
    }
    CHECK(cudaMemcpyAsync(&loss, out, 4, cudaMemcpyDeviceToHost, st));
    CHECK(cudaStreamSynchronize(st));
    CHECK(cudaEventRecord(t1));
    CHECK(cudaEventSynchronize(t1));
    float ms;
    CHECK(cudaEventElapsedTime(&ms, t0, t1));
    std::printf("%s: loss %.1f, %d steps in %.1f ms\n", fast ? "fast" : "slow", loss, steps, ms);
    return 0;
}"###;

/// `torchprof.py`, as run on laptopone.
const TORCHPROF_PY: &str = r###"# torchprof.py: a small convolutional network's training step, timed and profiled.
import sys, time
import torch
from torch import nn
from torch.profiler import ProfilerActivity, profile, schedule

torch.backends.cudnn.benchmark = len(sys.argv) > 1 and sys.argv[1] == "bench"
torch.manual_seed(0)
dev = "cuda"
model = nn.Sequential(
    nn.Conv2d(3, 64, 3, padding=1), nn.ReLU(),
    nn.Conv2d(64, 64, 3, padding=1), nn.ReLU(), nn.MaxPool2d(2),
    nn.Conv2d(64, 128, 3, padding=1), nn.ReLU(), nn.AdaptiveAvgPool2d(1),
    nn.Flatten(), nn.Linear(128, 10),
).to(dev)
opt = torch.optim.SGD(model.parameters(), lr=0.01)
x = torch.randn(128, 3, 64, 64, device=dev)
y = torch.randint(0, 10, (128,), device=dev)

def step():
    opt.zero_grad(set_to_none=True)
    loss = nn.functional.cross_entropy(model(x), y)
    loss.backward()
    opt.step()

times = []
for i in range(6):                         # the first steps, each timed alone
    torch.cuda.synchronize()
    t0 = time.perf_counter()
    step()
    torch.cuda.synchronize()
    times.append((time.perf_counter() - t0) * 1e3)
print("cudnn.benchmark", torch.backends.cudnn.benchmark, "steps 1-6 (ms):", " ".join(f"{t:.1f}" for t in times))
if torch.backends.cudnn.benchmark:
    sys.exit(0)

torch.cuda.reset_peak_memory_stats()
with profile(activities=[ProfilerActivity.CPU, ProfilerActivity.CUDA],
             schedule=schedule(wait=1, warmup=1, active=3),
             profile_memory=True) as prof:
    for _ in range(5):
        step()
        prof.step()
print(prof.key_averages().table(sort_by="cuda_time_total", row_limit=8))
print(prof.key_averages().table(sort_by="self_cuda_memory_usage", row_limit=4))
prof.export_chrome_trace("trace.json")
print("peak allocated:", torch.cuda.max_memory_allocated() // 2**20, "MiB")
print("\n".join(torch.cuda.memory_summary(abbreviated=True).splitlines()[:14]))"###;

/// `watch.sh` and `watch2.sh`, as run on laptopone.
const WATCH_SH: &str = r###"#!/bin/bash
# watch.sh: nvidia-smi dmon once a second while a program runs; prints the program's wall time.
nvidia-smi dmon -s puc -d 1 -c "$1" & d=$!
shift
sleep 1.5
t0=$(date +%s%N)
"$@"
t1=$(date +%s%N)
echo "$* took $(( (t1 - t0) / 1000000 )) ms"
wait $d"###;

const WATCH2_SH: &str = r###"#!/bin/bash
# watch2.sh: clocks, power and the reasons for a clock change, twice a second, while ./prof busy runs.
nvidia-smi --query-gpu=temperature.gpu,power.draw,enforced.power.limit,clocks.sm,clocks.max.sm,pstate,clocks_event_reasons.gpu_idle,clocks_event_reasons.sw_power_cap,clocks_event_reasons.sw_thermal_slowdown,clocks_event_reasons.hw_slowdown --format=csv -lms 500 & q=$!
sleep 0.7
./prof busy
sleep 0.3
kill $q"###;

/// `./watch.sh 6 ./prof util`, then `./watch.sh 6 ./prof busy`, on laptopone.
const DMON_RUN: &str = r###"# gpu    pwr  gtemp  mtemp     sm    mem    enc    dec    jpg    ofa   mclk   pclk
# Idx      W      C      C      %      %      %      %      %      %    MHz    MHz
    0      6     40      -      0      0      0      0      0      0    405    210
    0      6     40      -      0      0      0      0      0      0    405    210
    0      6     40      -      0      0      0      0      0      0   6001   1485
    0     23     45      -    100      0      0      0      0      0   6001   1980
util: done
    0     27     46      -    100      0      0      0      0      0   6001   1980
./prof util took 2631 ms
    0     25     45      -      0      0      0      0      0      0   6001   1980
# gpu    pwr  gtemp  mtemp     sm    mem    enc    dec    jpg    ofa   mclk   pclk
# Idx      W      C      C      %      %      %      %      %      %    MHz    MHz
    0     24     45      -      0      0      0      0      0      0   6001   1980
    0     24     45      -      0      0      0      0      0      0   6001   1980
    0     14     41      -      0      0      0      0      0      0    405    330
    0     49     53      -    100    100      0      0      0      0   6001   1942
busy: done
    0     60     55      -    100    100      0      0      0      0   6001   1935
./prof busy took 2614 ms
    0     40     48      -      0      0      0      0      0      0   6001   1987"###;

/// `./watch2.sh` on laptopone.
const WATCH2_RUN: &str = r###"temperature.gpu, power.draw [W], enforced.power.limit [W], clocks.current.sm [MHz], clocks.max.sm [MHz], pstate, clocks_event_reasons.gpu_idle, clocks_event_reasons.sw_power_cap, clocks_event_reasons.sw_thermal_slowdown, clocks_event_reasons.hw_slowdown
53, 15.99 W, 60.00 W, 1485 MHz, 2100 MHz, P0, Active, Not Active, Not Active, Not Active
53, 15.99 W, 60.00 W, 1485 MHz, 2100 MHz, P0, Active, Not Active, Not Active, Not Active
53, 16.01 W, 60.00 W, 1485 MHz, 2100 MHz, P5, Active, Not Active, Not Active, Not Active
55, 14.66 W, 60.00 W, 1485 MHz, 2100 MHz, P0, Not Active, Not Active, Not Active, Not Active
62, 29.34 W, 60.00 W, 1897 MHz, 2100 MHz, P0, Not Active, Active, Not Active, Not Active
63, 56.47 W, 60.00 W, 1800 MHz, 2100 MHz, P0, Not Active, Active, Not Active, Not Active
64, 59.99 W, 60.00 W, 1890 MHz, 2100 MHz, P0, Not Active, Active, Not Active, Not Active
busy: done
65, 59.65 W, 60.00 W, 1830 MHz, 2100 MHz, P0, Not Active, Active, Not Active, Not Active"###;

/// `nsys stats` on the slow version (the lines naming each report's script left out).
const NSYS_SLOW: &str = r###" ** CUDA API Summary (cuda_api_sum):

 Time (%)  Total Time (ns)  Num Calls   Avg (ns)   Med (ns)   Min (ns)  Max (ns)   StdDev (ns)           Name
 --------  ---------------  ---------  ----------  ---------  --------  ---------  -----------  ----------------------
     54.4        108431961          3  36143987.0    77315.0     73893  108280753   62472271.9  cudaMalloc
     29.8         59507487         40   1487687.2  1477760.5    494484    2585077     997348.7  cudaMemcpy
     12.2         24334886       5140      4734.4     4331.0      3283     177051       2996.4  cudaLaunchKernel

 ** CUDA GPU Kernel Summary (cuda_gpu_kern_sum):

 Time (%)  Total Time (ns)  Instances  Avg (ns)  Med (ns)  Min (ns)  Max (ns)  StdDev (ns)                    Name
 --------  ---------------  ---------  --------  --------  --------  --------  -----------  -----------------------------------------
     56.4         12699699       5120    2480.4    2496.0      2080      3072        179.1  saxpy(int, float, const float *, float *)
     43.6          9831286         20  491564.3  491817.0    489593    493721       1089.0  total(int, const float *, float *)

 ** CUDA GPU MemOps Summary (by Time) (cuda_gpu_mem_time_sum):

 Time (%)  Total Time (ns)  Count  Avg (ns)   Med (ns)   Min (ns)  Max (ns)  StdDev (ns)           Operation
 --------  ---------------  -----  ---------  ---------  --------  --------  -----------  ----------------------------
     99.7         50798653     20  2539932.6  2535453.0   2534556   2570716       8338.2  [CUDA memcpy Host-to-Device]
      0.2            89855      2    44927.5    44927.5       384     89471      62994.0  [CUDA memset]
      0.1            41792     21     1990.1     1952.0      1568      2464        174.3  [CUDA memcpy Device-to-Host]"###;

/// `nsys stats` on the fast version.
const NSYS_FAST: &str = r###" ** CUDA API Summary (cuda_api_sum):

 Time (%)  Total Time (ns)  Num Calls   Avg (ns)    Med (ns)   Min (ns)  Max (ns)   StdDev (ns)           Name
 --------  ---------------  ---------  ----------  ----------  --------  ---------  -----------  ----------------------
     59.1        110373932          3  36791310.7     76338.0     75779  110221815   63592682.2  cudaMalloc
     33.6         62863555         21   2993502.6      5727.0      5239   62708785   13682492.6  cudaMemcpyAsync
      5.7         10625616          1  10625616.0  10625616.0  10625616   10625616          0.0  cudaHostAlloc
      1.4          2697385         40     67434.6      4750.0      4260    2491489     393113.6  cudaLaunchKernel

 ** CUDA GPU Kernel Summary (cuda_gpu_kern_sum):

 Time (%)  Total Time (ns)  Instances  Avg (ns)  Med (ns)  Min (ns)  Max (ns)  StdDev (ns)                    Name
 --------  ---------------  ---------  --------  --------  --------  --------  -----------  -----------------------------------------
     64.5          9875608         20  493780.4  493865.0    490585    496537       1479.7  total(int, const float *, float *)
     35.5          5446552         20  272327.6  271804.5    270396    275836       1445.9  saxpy(int, float, const float *, float *)

 ** CUDA GPU MemOps Summary (by Time) (cuda_gpu_mem_time_sum):

 Time (%)  Total Time (ns)  Count  Avg (ns)   Med (ns)   Min (ns)  Max (ns)  StdDev (ns)           Operation
 --------  ---------------  -----  ---------  ---------  --------  --------  -----------  ----------------------------
     99.8         50222007     20  2511100.4  2508526.0   2507518   2516798       3863.1  [CUDA memcpy Host-to-Device]
      0.2            90079      2    45039.5    45039.5       384     89695      63152.4  [CUDA memset]
      0.0             1376      1     1376.0     1376.0      1376      1376          0.0  [CUDA memcpy Device-to-Host]"###;

/// `nsys analyze` on the slow version: the first rule's table, cut to three of its twenty rows.
const NSYS_RULE: &str = r###" ** CUDA Synchronous Memcpy (cuda_memcpy_sync):

The following are synchronous memory transfers that block the host. This does
not include host to device transfers of a memory block of 64 KB or less.

Suggestion: Use cudaMemcpy*Async() APIs instead.

 Duration (ns)  Start (ns)  Src Kind  Dst Kind  Bytes (MB)   PID    Device ID  Context ID  Green Context ID  Stream ID      API Name
 -------------  ----------  --------  --------  ----------  ------  ---------  ----------  ----------------  ---------  ----------------
       2570716   551666438  Pageable  Device        16.777  394926          0           1                            7  cudaMemcpy_v3020
       2545277   557249752  Pageable  Device        16.777  394926          0           1                            7  cudaMemcpy_v3020
       2544061   594090102  Pageable  Device        16.777  394926          0           1                            7  cudaMemcpy_v3020"###;

/// The step program alone, five runs of each version, on laptopone.
const STEP_RUN: &str = r###"slow: loss 880839.9, 20 steps in 78.3 ms
fast: loss 880839.9, 20 steps in 65.8 ms
slow: loss 880839.9, 20 steps in 78.2 ms
fast: loss 880839.9, 20 steps in 65.8 ms
slow: loss 880839.9, 20 steps in 78.1 ms
fast: loss 880839.9, 20 steps in 65.8 ms
slow: loss 880839.9, 20 steps in 78.0 ms
fast: loss 880839.9, 20 steps in 65.7 ms
slow: loss 880839.9, 20 steps in 78.1 ms
fast: loss 880839.9, 20 steps in 65.8 ms"###;

/// `ncu` without root on laptopone.
const REFUSED: &str = r###"==PROF== Connected to process 393137 (~/learn-compute/gpus/profiling/prof)
==ERROR== ERR_NVGPUCTRPERM - The user does not have permission to access NVIDIA GPU Performance Counters on the target device 0. For instructions on enabling permissions and to get more information see https://developer.nvidia.com/ERR_NVGPUCTRPERM
layout: done
==PROF== Disconnected from process 393137"###;

/// `ncu` with `sudo` on laptopone.
const NCU_RUN: &str = r###"==WARNING== Note: Running with unmodified GPU clocks. If not controlled otherwise, profiling results may be inconsistent.
==PROF== Connected to process 393193 (~/learn-compute/gpus/profiling/prof)
==PROF== Profiling "moveAos(Particle *, int, float)" - 0: 0%....50%....100% - 44 passes
==PROF== Profiling "moveSoa" - 1: 0%....50%....100% - 44 passes
layout: done
==PROF== Disconnected from process 393193
==PROF== Report: ~/learn-compute/gpus/profiling/layout.ncu-rep"###;

/// The details page of `moveAos`, first part.
const AOS_ONE: &str = r###"  moveAos(Particle *, int, float) (16384, 1, 1)x(256, 1, 1), Context 1, Stream 7, Device 0, CC 8.6
    Warning: Data collection happened without fixed GPU frequencies. Profiling results may be inconsistent.
    Section: GPU Speed Of Light Throughput
    ----------------------- ----------- ------------
    Metric Name             Metric Unit Metric Value
    ----------------------- ----------- ------------
    DRAM Frequency                  Ghz         5.99
    SM Frequency                    Ghz         1.48
    Elapsed Cycles                cycle      2210516
    Memory Throughput                 %        94.00
    DRAM Throughput                   %        94.00
    Duration                         ms         1.49
    L1/TEX Cache Throughput           %        23.03
    L2 Cache Throughput               %        25.80
    SM Active Cycles              cycle   2552033.50
    Compute (SM) Throughput           %         2.04
    ----------------------- ----------- ------------
    …
    Section: Memory Workload Analysis
    --------------------------------------- ----------- ------------
    Metric Name                             Metric Unit Metric Value
    --------------------------------------- ----------- ------------
    Memory Throughput                           Gbyte/s       180.15
    Mem Busy                                          %        25.80
    Max Bandwidth                                     %        94.00
    L1/TEX Hit Rate                                   %        66.32
    L2 Hit Rate                                       %        50.05
    --------------------------------------- ----------- ------------

    Section: Memory Workload Analysis Tables
    OPT   Est. Speedup: 41.12%
          The memory access pattern for global loads from DRAM might not be optimal. On average, only 4.0 of the 32
          bytes transmitted per sector are utilized by each thread. This applies to the 99.9% of sectors missed in L2.
          This could possibly be caused by a stride between threads. Check the Source Counters section for uncoalesced
          global loads."###;

/// The details page of `moveAos`, second part.
const AOS_TWO: &str = r###"    Section: Scheduler Statistics
    ---------------------------- ----------- ------------
    Metric Name                  Metric Unit Metric Value
    ---------------------------- ----------- ------------
    One or More Eligible                   %         0.90
    Issued Warp Per Scheduler                        0.01
    No Eligible                            %        99.10
    Active Warps Per Scheduler          warp         8.17
    Eligible Warps Per Scheduler        warp         0.01
    ---------------------------- ----------- ------------
    …
    Section: Warp State Statistics
    ---------------------------------------- ----------- ------------
    Metric Name                              Metric Unit Metric Value
    ---------------------------------------- ----------- ------------
    Warp Cycles Per Issued Instruction             cycle       906.86
    Warp Cycles Per Executed Instruction           cycle       908.88
    Avg. Active Threads Per Warp                                   32
    Avg. Not Predicated Off Threads Per Warp                    29.71
    ---------------------------------------- ----------- ------------

    OPT   Est. Speedup: 5.997%
          On average, each warp of this workload spends 423.0 cycles being stalled waiting for a scoreboard dependency
          on a L1TEX (local, global, surface, texture) operation. Find the instruction producing the data being waited
          upon to identify the culprit. To reduce the number of cycles waiting on L1TEX data accesses verify the
          memory access patterns are optimal for the target architecture, attempt to increase cache hit rates by
          increasing data locality (coalescing), or by changing the cache configuration. Consider moving frequently
          used data to shared memory. This stall type represents about 46.6% of the total average of 906.9 cycles
          between issuing two instructions.
    …
    Section: Occupancy
    ------------------------------- ----------- ------------
    Metric Name                     Metric Unit Metric Value
    ------------------------------- ----------- ------------
    Block Limit SM                        block           16
    Block Limit Registers                 block           16
    Block Limit Shared Mem                block            8
    Block Limit Warps                     block            6
    Theoretical Active Warps per SM        warp           48
    Theoretical Occupancy                     %          100
    Achieved Occupancy                        %        68.60
    Achieved Active Warps Per SM           warp        32.93
    ------------------------------- ----------- ------------
    …
    Section: Source Counters
    ------------------------- ----------- ------------
    Metric Name               Metric Unit Metric Value
    ------------------------- ----------- ------------
    Branch Instructions Ratio           %         0.14
    Branch Instructions              inst       262144
    Branch Efficiency                   %            0
    Avg. Divergent Branches      branches            0
    ------------------------- ----------- ------------

    OPT   Est. Speedup: 86.39%
          This workload has uncoalesced global accesses resulting in a total of 11010048 excessive sectors (88% of the
          total 12582912 sectors). Check the L2 Theoretical Sectors Global Excessive table for the primary source
          locations. The CUDA Programming Guide"###;

/// The metrics asked for on the raw page.
const RAW_CMD: &str = r###"M=gpu__time_duration.sum,dram__bytes_read.sum,dram__bytes_write.sum,\
l1tex__t_requests_pipe_lsu_mem_global_op_ld.sum,l1tex__t_sectors_pipe_lsu_mem_global_op_ld.sum,\
l1tex__t_requests_pipe_lsu_mem_global_op_st.sum,l1tex__t_sectors_pipe_lsu_mem_global_op_st.sum,\
l1tex__t_sector_hit_rate.pct,lts__t_sector_hit_rate.pct,lts__t_sectors_srcunit_tex_op_read.sum,\
sm__warps_active.avg.pct_of_peak_sustained_active,sm__maximum_warps_per_active_cycle_pct,\
smsp__thread_inst_executed_per_inst_executed.ratio,l1tex__data_bank_conflicts_pipe_lsu_mem_shared_op_ld.sum,\
l1tex__data_pipe_lsu_wavefronts_mem_shared_op_ld.sum,smsp__inst_executed.sum,\
dram__throughput.avg.pct_of_peak_sustained_elapsed
ncu --import layout.ncu-rep --page raw --metrics $M --print-units base"###;

/// The raw page of the layout pair: the lines the text uses.
const RAW_LAYOUT: &str = r###"  moveAos(Particle *, int, float) (16384, 1, 1)x(256, 1, 1), Context 1, Stream 7, Device 0, CC 8.6
  Metric Name                                              Metric Unit         Metric Value
  -------------------------------------------------------- ----------- --------------------
  dram__bytes_read.sum                                            byte            134230144
  dram__bytes_write.sum                                           byte            133946752
  gpu__time_duration.sum                                            ns              1488608
  l1tex__t_requests_pipe_lsu_mem_global_op_ld.sum                                    262144
  l1tex__t_requests_pipe_lsu_mem_global_op_st.sum                                    131072
  l1tex__t_sector_hit_rate.pct                                       %                66.32
  l1tex__t_sectors_pipe_lsu_mem_global_op_ld.sum                sector              8388608
  l1tex__t_sectors_pipe_lsu_mem_global_op_st.sum                sector              4194304
  lts__t_sector_hit_rate.pct                                         %                50.05
  lts__t_sectors_srcunit_tex_op_read.sum                        sector              4200152
  …
  moveSoa(float *, const float *, int, float) (16384, 1, 1)x(256, 1, 1), Context 1, Stream 7, Device 0, CC 8.6
  Metric Name                                              Metric Unit         Metric Value
  -------------------------------------------------------- ----------- --------------------
  dram__bytes_read.sum                                            byte             33611136
  dram__bytes_write.sum                                           byte             16585088
  gpu__time_duration.sum                                            ns               277856
  l1tex__t_requests_pipe_lsu_mem_global_op_ld.sum                                    262144
  l1tex__t_requests_pipe_lsu_mem_global_op_st.sum                                    131072
  l1tex__t_sector_hit_rate.pct                                       %                32.07
  l1tex__t_sectors_pipe_lsu_mem_global_op_ld.sum                sector              1048576
  l1tex__t_sectors_pipe_lsu_mem_global_op_st.sum                sector               524288
  lts__t_sector_hit_rate.pct                                         %                33.37
  lts__t_sectors_srcunit_tex_op_read.sum                        sector              1048576"###;

/// The raw page of the transpose pair.
const RAW_TRANS: &str = r###"  void transposeTiled<0>(const float *, float *, int) (128, 128, 1)x(32, 32, 1), Context 1, Stream 7, Device 0, CC 8.6
  Metric Name                                              Metric Unit         Metric Value
  -------------------------------------------------------- ----------- --------------------
  gpu__time_duration.sum                                            ns              1168448
  l1tex__data_bank_conflicts_pipe_lsu_mem_shared_op_ld.sum                         16287118
  l1tex__data_pipe_lsu_wavefronts_mem_shared_op_ld.sum                             16810949
  …
  void transposeTiled<1>(const float *, float *, int) (128, 128, 1)x(32, 32, 1), Context 1, Stream 7, Device 0, CC 8.6
  Metric Name                                              Metric Unit         Metric Value
  -------------------------------------------------------- ----------- --------------------
  gpu__time_duration.sum                                            ns               811040
  l1tex__data_bank_conflicts_pipe_lsu_mem_shared_op_ld.sum                            39728
  l1tex__data_pipe_lsu_wavefronts_mem_shared_op_ld.sum                               563924"###;

/// The rule on the details page of `transposeTiled<0>`.
const TRANS_RULE: &str = r###"    Section: Memory Workload Analysis Tables
    OPT   Est. Speedup: 50.09%
          The memory access pattern for shared loads might not be optimal and causes on average a 32.1 - way bank
          conflict across all 524288 shared load requests.This results in 16287118 bank conflicts,  which represent
          96.88% of the overall 16810949 wavefronts for shared loads. Check the Source Counters section for
          uncoalesced shared loads."###;

/// The source page of `transposeTiled<0>`.
const SRC_CMD: &str = r###"ncu --import trans.ncu-rep --page source --print-source cuda,sass --kernel-name regex:'transposeTiled' \
    --launch-count 1 --metrics inst_executed,derived__memory_l1_conflicts_shared_nway"###;

const SRC_RUN: &str = r###"Address            Source                                                       Instru  L1 Con
                                                                                ctions  flicts
                                                                                 Execu   Share
                                                                                ted     d N-Wa
                                                                                        y
71                 tile[threadIdx.y][threadIdx.x] = a[y * n + x];               3670016 1
------------------ ------------------------------------------------------------ ------- ------
    0x7147b3289920       IMAD.MOV.U32 R8, RZ, RZ, 0x4                           524288  0
    0x7147b3289930       ULDC.64 UR4, c[0x0][0x118]                             524288  0
    ...                 ...                                                     -       -
    0x7147b3289990       IMAD R3, R3, c[0x0][0x170], R0                         524288  0
    0x7147b32899a0       IMAD.WIDE R2, R3, R8, c[0x0][0x160]                    524288  0
    0x7147b32899b0       LDG.E R2, [R2.64]                                      524288  0
    0x7147b32899c0       LEA R11, R6, R4, 0x5                                   524288  0
    ...                 ...                                                     -       -
    0x7147b3289a20       STS [R11.X4], R2                                       524288  1
…
Address            Source                                                       Instru  L1 Con
                                                                                ctions  flicts
                                                                                 Execu   Share
                                                                                ted     d N-Wa
                                                                                        y
75                 b[y * n + x] = tile[threadIdx.x][threadIdx.y];               2621440 32
------------------ ------------------------------------------------------------ ------- ------
    0x7147b32899d0       IMAD R7, R4, 0x20, R6                                  524288  0
    ...                 ...                                                     -       -
    0x7147b3289a00       IMAD R5, R5, c[0x0][0x170], R0                         524288  0
    0x7147b3289a10       IMAD.WIDE R4, R5, R8, c[0x0][0x168]                    524288  0
    ...                 ...                                                     -       -
    0x7147b3289a40       LDS R7, [R7.X4]                                        524288  32
    0x7147b3289a50       STG.E [R4.64], R7                                      524288  0
------------------ ------------------------------------------------------------ ------ ------"###;

/// The raw page of the stride-8 gather and the scatter.
const RAW_COAL: &str = r###"  gather(const float *, float *, int, int) (16384, 1, 1)x(256, 1, 1), Context 1, Stream 7, Device 0, CC 8.6
  Metric Name                                              Metric Unit         Metric Value
  -------------------------------------------------------- ----------- --------------------
  dram__bytes_read.sum                                            byte            134259328
  gpu__time_duration.sum                                            ns               817696
  l1tex__t_requests_pipe_lsu_mem_global_op_ld.sum                                    131072
  l1tex__t_sectors_pipe_lsu_mem_global_op_ld.sum                sector              4194304
  lts__t_sector_hit_rate.pct                                         %                11.15
  …
  scatter(const float *, float *, int) (16384, 1, 1)x(256, 1, 1), Context 1, Stream 7, Device 0, CC 8.6
  Metric Name                                              Metric Unit         Metric Value
  -------------------------------------------------------- ----------- --------------------
  dram__bytes_read.sum                                            byte            134225152
  gpu__time_duration.sum                                            ns              1610176
  l1tex__t_requests_pipe_lsu_mem_global_op_ld.sum                                    131072
  l1tex__t_sectors_pipe_lsu_mem_global_op_ld.sum                sector              4194304
  lts__t_sector_hit_rate.pct                                         %                11.14"###;

/// `torchprof.py` on laptopone: the two tables cut to six of their fifteen columns.
const TORCH_TABLE: &str = r###"Name   Self CUDA  Self CUDA %  CUDA total  Self CUDA Mem  # of Calls
autograd::engine::evaluate_function: ConvolutionBack...     0.000us        0.00%    89.771ms       -1.03 GB           9
                                   ConvolutionBackward0     0.000us        0.00%    89.771ms            0 B           9
                             aten::convolution_backward    83.654ms       37.61%    89.771ms      480.00 MB           9
                                          ProfilerStep*     0.000us        0.00%    58.305ms       -2.16 GB           3
                                          ProfilerStep*    58.296ms       26.21%    58.296ms            0 B           3
                                           aten::conv2d     0.000us        0.00%    42.072ms            0 B           9
                                      aten::convolution     0.000us        0.00%    42.072ms            0 B           9
                                     aten::_convolution     0.000us        0.00%    42.072ms            0 B           9
Self CPU time total: 228.661ms
Self CUDA time total: 222.419ms

                                                   Name   Self CUDA  Self CUDA %  CUDA total  Self CUDA Mem  # of Calls
                                aten::cudnn_convolution    31.077ms       13.97%    31.077ms      960.00 MB           9
                                        aten::clamp_min    11.162ms        5.02%    11.162ms      960.00 MB           9
                               aten::threshold_backward    16.550ms        7.44%    16.550ms      960.00 MB           9
                             aten::convolution_backward    83.654ms       37.61%    89.771ms      480.00 MB           9
Self CPU time total: 228.661ms
Self CUDA time total: 222.419ms"###;

/// The memory lines of the same run.
const TORCH_MEM: &str = r###"peak allocated: 648 MiB
|===========================================================================|
|                  PyTorch CUDA memory summary, device ID 0                 |
|---------------------------------------------------------------------------|
|            CUDA OOMs: 0            |        cudaMalloc retries: 0         |
|===========================================================================|
|        Metric         | Cur Usage  | Peak Usage | Tot Alloc  | Tot Freed  |
|---------------------------------------------------------------------------|
| Allocated memory      |   7037 KiB | 664438 KiB |  25239 MiB |  25232 MiB |
|---------------------------------------------------------------------------|
| Active memory         |   7037 KiB | 664438 KiB |  25239 MiB |  25232 MiB |
|---------------------------------------------------------------------------|
| Requested memory      |   7034 KiB | 663539 KiB |  25228 MiB |  25221 MiB |
|---------------------------------------------------------------------------|
| GPU reserved memory   |   1118 MiB |   1118 MiB |   1118 MiB |      0 B   |"###;

/// The first line of `torchprof.py`, five runs without and five with `cudnn.benchmark` (the first is the profiling run).
const BENCH_RUN: &str = r###"cudnn.benchmark False steps 1-6 (ms): 420.8 62.3 62.3 61.5 59.0 58.8
cudnn.benchmark True steps 1-6 (ms): 2745.3 55.1 55.8 55.6 55.7 56.1
cudnn.benchmark False steps 1-6 (ms): 336.8 62.3 62.2 59.5 59.0 58.7
cudnn.benchmark True steps 1-6 (ms): 1615.8 55.2 56.3 56.7 56.8 56.6
cudnn.benchmark False steps 1-6 (ms): 336.1 62.3 62.3 60.0 58.8 58.6
cudnn.benchmark True steps 1-6 (ms): 1622.3 55.0 56.0 55.8 55.7 56.0
cudnn.benchmark False steps 1-6 (ms): 338.4 62.4 62.3 60.5 59.0 58.9
cudnn.benchmark True steps 1-6 (ms): 1619.1 55.5 55.5 55.6 55.8 56.1
cudnn.benchmark False steps 1-6 (ms): 338.2 62.3 60.5 59.1 59.0 59.3
cudnn.benchmark True steps 1-6 (ms): 1614.0 54.4 56.0 56.3 55.9 56.0"###;

// Numbers the text and the questions take from the runs above.

/// `dram__bytes_read.sum` and `dram__bytes_write.sum` of `moveAos`, and its particles.
const AOS_READ: f64 = 134_230_144.0;
const AOS_WRITE: f64 = 133_946_752.0;
const PARTICLES: f64 = 4_194_304.0;
/// `saxpyHeld`: achieved occupancy in percent, of an SM's 48 warps.
const HELD_ACHIEVED: f64 = 15.86;
/// The step program under Nsight Systems: the 5 120 small SAXPYs' total, and one large SAXPY's average, in ns.
const SMALL_TOTAL_NS: f64 = 12_699_699.0;
const LARGE_AVG_NS: f64 = 272_327.6;
const STEPS: f64 = 20.0;
/// `torchprof.py`: medians of five runs, in ms, of the first step and of the sixth, without and with benchmarking.
const FIRST_OFF: f64 = 338.2;
const FIRST_ON: f64 = 1619.1;
const SIXTH_OFF: f64 = 58.8;
const SIXTH_ON: f64 = 56.1;

fn aos_bytes() -> f64 {
    (AOS_READ + AOS_WRITE) / PARTICLES
}

fn held_warps() -> f64 {
    HELD_ACHIEVED / 100.0 * 48.0
}

fn small_ratio() -> f64 {
    SMALL_TOTAL_NS / STEPS / LARGE_AVG_NS
}

fn payback() -> f64 {
    (FIRST_ON - FIRST_OFF) / (SIXTH_OFF - SIXTH_ON)
}

/// The commands the learner runs (the toolkit's folder is `~/cuda`, as installed in lesson 5).
const TASK_CMDS: &str = r###". ~/cuda/env.sh
mkdir -p ~/prof && cd ~/prof                 # prof.cu, step.cu, torchprof.py, watch.sh, watch2.sh here
cat /sys/class/power_supply/A*/online        # 1: on mains power
nvidia-smi --query-compute-apps=pid,used_memory --format=csv   # nothing else on the GPU?
nvcc -O2 -arch=sm_86 -lineinfo -o prof prof.cu
nvcc -O2 -arch=sm_86 -o step step.cu
./watch.sh 6 ./prof util && ./watch.sh 6 ./prof busy && ./watch2.sh
for r in 1 2 3 4 5; do ./step slow; ./step fast; done
nsys profile --trace=cuda,osrt --sample=none --cpuctxsw=none -o step-slow --force-overwrite true ./step slow
nsys profile --trace=cuda,osrt --sample=none --cpuctxsw=none -o step-fast --force-overwrite true ./step fast
nsys stats --report cuda_api_sum,cuda_gpu_kern_sum,cuda_gpu_mem_time_sum,cuda_gpu_mem_size_sum step-slow.nsys-rep
nsys analyze -r gpu_gaps,gpu_time_util,cuda_memcpy_sync,cuda_memcpy_async step-slow.nsys-rep
ncu ./prof layout                            # without root: ERR_NVGPUCTRPERM
mkdir -p tmp
for p in layout coal occ div trans; do
  sudo -n env PATH=$CUDA_ENV/bin:/usr/bin:/bin LD_LIBRARY_PATH=$CUDA_ENV/lib TMPDIR=$PWD/tmp \
    timeout 60 $CUDA_ENV/bin/ncu --set full --import-source yes --clock-control none -o $p ./prof $p
done
sudo -n chown $USER: layout.ncu-rep coal.ncu-rep occ.ncu-rep div.ncu-rep trans.ncu-rep
ncu --import layout.ncu-rep --page details
ncu --import layout.ncu-rep --print-summary per-kernel
# activate the PyTorch environment of *Where the time goes in a training step* first
python torchprof.py && python torchprof.py bench"###;

#[allow(clippy::too_many_lines)]
fn profiling() -> Lesson {
    Lesson::new("gpus", "profiling", "Profiling a GPU program", 35)
    .summary("Time a kernel without fooling yourself, read nvidia-smi's utilisation, power and clocks for what they are, find idle gaps, copies and tiny kernels on an Nsight Systems time line, read one kernel's Nsight Compute report section by section to the line that costs, profile a PyTorch step, and follow a method from the time line to one change and a re-measure, all on laptopone.")
    .text(
        r#"
**From inferring to measuring.** *Coalescing, occupancy and other reasons a kernel is slow* timed pairs of kernels from outside and explained each time by a rule. It ended with questions a time cannot answer: why a scattered read ran at half the speed the sector rule predicts, whether the array of structures really moved 64 bytes a particle, how the occupancy the hardware achieved compares with the formula, and why a branch that splits every warp cost less than both its sides. This lesson answers them with the profilers, says where even the profiler leaves a question open, and turns what it did into a method.

Three tools, from coarse to fine, each from its own documentation at the version installed on laptopone: `nvidia-smi` of driver 595.112.07, which says whether a kernel is running at all; **Nsight Systems** 2026.3.2 (`nsys`), a time line of a whole program: CPU threads, CUDA calls, kernels, copies; and **Nsight Compute** 2026.1.1 (`ncu`), one kernel in depth, from the GPU's own performance counters. Then PyTorch's own profiler, for the place you will use them most. All of it ran on laptopone (RTX 3050 Ti Laptop GPU, CUDA 13.2 Update 2, mains power, nothing else on the GPU), in a folder of its own, with the toolkit and both profilers as installed in *Writing and launching a kernel*. The programs are short and quoted whole in the task at the end; every output below is real and the text says where lines were cut.

**The first trap, once more.** *Writing and launching a kernel* timed SAXPY three ways and found the bare host clock wrong by a factor of about 370: a launch returns before the kernel runs. The rules, from the Best Practices Guide v13.2 (9.1.1): "many CUDA API functions are asynchronous", so "it is necessary to synchronize the CPU thread with the GPU by calling `cudaDeviceSynchronize()`" before reading a host timer, and such synchronisation points "imply a stall in the GPU's processing pipeline" and "should be used sparingly". Or events (9.1.2): "The device will record a timestamp for the event when it reaches that event in the stream", with "a resolution of approximately half a microsecond". The Runtime API v13.2 adds the two details that bite. `cudaEventRecord` "Captures in event the contents of stream at the time of this call", and `cudaEventElapsedTime` returns `cudaErrorNotReady` if the events have been recorded "but one or both of them has not yet been completed": you wait on the stop event (`cudaEventSynchronize`) before you read it. And "If either event was last recorded in a non-NULL stream, the resulting time may be greater than expected", because other streams' work may run between them.

*Measuring without fooling yourself* added the rest, and it holds on a GPU: a first run that is not timed (the first launch in a process also loads the module and raises the clocks: in the profiles below, the first kernel of a process ran its SMs at 1.48 GHz and the next at 1.97), several repetitions, the median and the spread, and a second method that agrees. A profiler is a measurement too, with its own overhead; each tool below says what it costs.
"#,
    )
    .figure(
        fig("prof-timer"),
        "A model of a host thread that launches kernels A, B and C, of 3, 5 and 2 ms, one after another into one stream. Each launch and each `cudaEventRecord` takes the host 5 µs, and the waits, clock readings and `cudaEventElapsedTime` take no time of their own: the model's choices; a kernel starts when its launch has returned and the kernel before it has finished. Pick the timer, move the start and the stop between the launches, and choose whether the program synchronises before each reading (for events: `cudaEventSynchronize(stop)` before `cudaEventElapsedTime`). The program is printed as it now stands; under it, the host's time line with the clock readings and the GPU's with the kernels and the event timestamps.",
    )
    .goal(
        "twoways",
        "Time kernel B alone correctly, once with the host clock and once with events.",
        fig("prof-timer"),
        "ways=2",
        "Start between A and B, stop between B and C, and for the host clock turn synchronisation on: the start waits for A to finish, and the stop for B, so the reading is B's 5 ms plus the 5 µs of its launch call. With events the reading is B's 5.000 ms exactly: the start event is stamped when the GPU reaches it, after A, and the stop after B, whatever the host was doing.\n\nNow turn synchronisation off. The host clock reads 5 µs, the launch call, which is the trap of the kernel lesson; with the start before A and the stop after C it reads 15 µs for 10 ms of work. The events read nothing at all: the host asks before the GPU has reached the stop event, and `cudaEventElapsedTime` returns `cudaErrorNotReady`.",
    )
    .hint("The host clock needs a wait for the GPU before each reading; events need the GPU to have passed the stop event before you ask.")
    .text(&format!(
        r#"
**nvidia-smi: is a kernel running?** The query fields, as `nvidia-smi --help-query-gpu` of driver 595.112.07 defines them. `utilization.gpu`: "Percent of time over the past sample period during which one or more kernels was executing on the GPU", with a sample period "between 1 second and 1/6 second depending on the product" (the definition *Where the time goes in a training step* quoted). `utilization.memory`: the same for "global (device) memory was being read or written". `power.draw`: "On Ampere or newer devices, returns average power draw over 1 sec", "accurate to within +/- 5 watts". `clocks.sm` is the SM clock now, `clocks.max.sm` its maximum, and the `clocks_event_reasons.*` fields say why the clock is below what was asked: `sw_power_cap`, "SW Power Scaling algorithm is reducing the clocks below requested clocks because the GPU is consuming too much power"; `sw_thermal_slowdown`, because "GPU temperature is higher than Max Operating Temp"; `hw_slowdown`, which reduces "the core clocks by a factor of 2 or more". `nvidia-smi dmon` prints one line a second of the same (`-s puc`: power and temperature, utilisation, clocks).

Two programs, watched by `dmon` on laptopone: `./prof util` launches 3 000 kernels of **one warp** each, back to back, each spinning for 1.5 million cycles; `./prof busy` launches 2 000 SAXPYs over 2²⁴ floats, on every SM. `watch.sh`:

```bash
{WATCH_SH}
```

```
{DMON_RUN}
```

Both read 100% in the `sm` column. One warp on one SM of 20, doing nothing but read a clock, is as "utilised" as SAXPY at the memory's roof; what tells them apart is in the other columns: 0% against 100% memory, 23 to 27 W against 49 to 60 W. Utilisation says that *a* kernel ran, not how much of the GPU it used: 100% with tiny kernels says nothing about efficiency, and a low figure in training is a GPU waiting, usually for its loader, which is not the GPU's fault.

**Throttling on a laptop.** The same SAXPY watched twice a second with the reasons (`watch2.sh`, in the task):

```
{WATCH2_RUN}
```

Idle, the reason is `gpu_idle`. Under load the board reached 60 W, its `enforced.power.limit` ("The power management algorithm's power ceiling"), and `sw_power_cap` turned Active: the SM clock settled at 1 800 to 1 900 MHz of a possible 2 100, at 65 °C, no thermal reason. So on laptopone a memory-bound kernel already runs into the power cap, and a long run gets warmer and may meet the thermal reasons too. What to watch on his laptops while timing: `cat /sys/class/power_supply/A*/online` (1 on mains; on battery the laptop may allow less power), `temperature.gpu`, `clocks.sm` against `clocks.max.sm`, and the reasons; time after a warm-up, keep runs short, and compare timings only at the same clock.
"#
    ))
    .figure(
        fig("prof-util"),
        "A model of 20 SMs, one row each, over 5 ms. Kernels of the length you set run with the gap you set between them, each on as many SMs as you set (a kernel of one block uses one SM). Utilisation is computed as `nvidia-smi` defines it, the share of time a kernel runs; the share of the GPU's capacity used is the model's: the time share times the SMs in use ÷ 20, as if each busy SM were fully used. It starts at kernels and gaps of 500 µs on all 20 SMs.",
    )
    .goal(
        "full",
        "Make `nvidia-smi` read 100% while the kernels use a tenth of the GPU's capacity or less.",
        fig("prof-util"),
        "full=1",
        "A gap of 0 and kernels on 2 SMs or 1: utilisation 100%, capacity 10% or 5%, whatever the kernel's length. That is `./prof util` above, one warp on one SM read as 100%. The definition counts time in which *one or more kernels* run, so it cannot see how wide a kernel is.\n\nThe other direction: kernels and gaps of equal length read 50% on 20 SMs or on 1. For a time line of 1 ms kernels with 1 ms gaps, the share is 50% at any width; for one of 50 µs gaps between 450 µs kernels, 90%. A dashboard that shows 90% has told you about gaps, never about the work inside the kernels.",
    )
    .hint("Remove the gaps, then narrow the kernels.")
    .text(&format!(
        r#"
**Nsight Systems: the whole program on a time line.** Its User Guide (2026.3.2, *Basic CUDA trace*) names the two parts: the CUDA API trace, a "trace of CUDA Runtime and CUDA Driver calls made by the application", and the CUDA workload trace, a "trace of activity happening on the GPU, which includes memory operations (e.g., Host-to-Device memory copies) and kernel executions". It needs no root for that: every `nsys` run below ran as a normal user. What it cannot do there is CPU sampling: laptopone's `/proc/sys/kernel/perf_event_paranoid` is 4, and the guide says "The system’s paranoid level must be 2 or lower", and its table marks CPU IP/backtrace sampling "not available" at "3 or greater". So the runs below turn sampling and context-switch tracing off and trace CUDA and OS runtime calls only.

The program, `step.cu` (whole in the task), is a loop of 20 "training steps" in two versions. The slow one copies a 16 MiB batch in from pageable memory with `cudaMemcpy`, works on it with 256 SAXPYs of 16 384 elements each, sums the result with a one-block kernel `total`, and copies that one number back every step, as a loop that prints its loss does. The fast one uses pinned memory and `cudaMemcpyAsync`, one SAXPY over all 2²² elements, and reads the number once at the end. Both time their loop with events. Alone, five runs each:

```
{STEP_RUN}
```

Under the profiler, `nsys profile --trace=cuda,osrt --sample=none --cpuctxsw=none -o step-slow ./step slow`, then `nsys stats` with four of its reports, the API summary cut to its largest rows (`--report cuda_api_sum,cuda_gpu_kern_sum,cuda_gpu_mem_time_sum,cuda_gpu_mem_size_sum`):

```
{NSYS_SLOW}
```

Read it as the time line's summary. 5 140 launches, 4.7 µs each on the host; 5 120 SAXPYs of 2.48 µs each on the GPU; 20 copies of 2.54 ms. And the time line itself (`nsys stats --report cuda_gpu_trace` prints it as rows of start and length; the GUI draws it): in the second step, the 256 small SAXPYs spread over 2.09 ms of which they ran 0.63, and over the whole loop the GPU was doing something in 70% of the time from the first copy to the end.
"#
    ))
    .figure(
        fig("prof-timeline"),
        "One step of each of three programs, drawn as Nsight Systems draws a time line: a row for the CPU thread, one for the CUDA calls, one for kernels and one for copies. The step of \"copy\" is the fast version of `step.cu` with its batch copied synchronously from pageable memory (2.54 ms, then 0.27 and 0.49 ms of kernels, as measured under nsys); \"tiny\" is 256 kernels of 2.5 µs, one every 8.2 µs (as the traced run spread them, 256 over 2.09 ms) on data already on the GPU, then `total`; \"loader\" spends 6 ms preparing a batch in Python, then copies 4 MiB from pinned memory and runs 2.5 ms of kernels: those numbers are the model's choice. Pick a program, name the cause of its slowness, and press Check.",
    )
    .goal(
        "diagnose",
        "Name the cause in all three programs.",
        fig("prof-timeline"),
        "diagnosed=3",
        "\"copy\": a copy inside the loop. The kernel row is empty for 2.54 of 3.36 ms while the batch crosses PCIe, and the CPU is blocked in `cudaMemcpy` for all of it. Keep data on the GPU across steps, or overlap the next batch's copy with this step's kernels from pinned memory, as *Host and device: transfers and pinned memory* showed.\n\n\"tiny\": many tiny kernels. The GPU is never idle long, yet each kernel lasts 2.5 µs and starts about 8 µs after the one before: the launches set the pace. One kernel over the same data took 0.27 ms against 256 × 2.5 µs = 0.64 ms of kernel time alone.\n\n\"loader\": the GPU waits for the CPU. For 6 of 9.2 ms the GPU rows are empty and the CPU row is busy: no GPU change helps; the data pipeline of *Data loading as the usual bottleneck* does (workers, pinned batches, prefetching).",
    )
    .hint("Look first at where the GPU rows are empty, then at what the CPU row is doing at that moment. Where nothing is empty, look at how long each kernel is.")
    .text(&format!(
        r#"
**The repair, measured again.** The fast version under the same command:

```
{NSYS_FAST}
```

40 launches instead of 5 140; one SAXPY of 272 µs where 256 small ones took 635 µs of GPU time a step; no copy back inside the loop; and over the loop the GPU did something 99.6% of the time. Without the profiler, 65.8 ms instead of 78.1 for 20 steps. Two things it shows next. The copy did not get faster: 2.51 ms on the GPU against 2.54, both near 6.7 GB/s on laptopone's link; what pinning saved is the CPU's blocking, and the step is now 76% copy. And the heaviest kernel is now `total`, 0.49 ms on one block, one SM of 20: 100% utilisation of the kind the last figure built.

**The tool's own cost.** Traced, the slow loop took about 105 ms from its first copy to its end, against 78.1 ms alone: about 5 µs more for each of its 5 140 launches. The tracing is light per call and heavy when calls are many; compare a profiled run only with a profiled run.

**Rules instead of reading.** `nsys analyze` runs "expert system rules" over the same report (`gpu_gaps`, `gpu_time_util`, `cuda_memcpy_sync`, `cuda_memcpy_async` and more: `nsys analyze --help-rules`). On the slow version, `nsys analyze -r cuda_memcpy_sync step-slow.nsys-rep`, cut to three of its twenty rows:

```
{NSYS_RULE}
```

On the fast version the same rule found nothing, and `cuda_memcpy_async` flagged the one `cudaMemcpyAsync` into pageable memory at the end: "PAGEABLE memory which causes asynchronous CUDA memcpy operations to block". `gpu_gaps` found nothing in either: its threshold is a GPU "idle for more than 500ms", made for long runs, not for a 6 µs gap repeated 5 000 times. The rules are a check, not a substitute for looking.
"#
    ))
    .about(
        "small",
        "In the slow version each step ran 256 SAXPYs on 16 384 elements each: 12 699 699 ns of GPU time for all 5 120 of the 20 steps. The fast version ran one SAXPY on all 2²² elements in 272 328 ns on average. How many times as much GPU time did the small kernels take for the same work? (Kernel time only, not the gaps between launches.)",
        (small_ratio() * 100.0).round() / 100.0,
        0.05,
        "times",
        &format!(
            "12 699 699 ns ÷ 20 steps = 634 985 ns a step, ÷ 272 328 = {}. Each small kernel runs 64 blocks, on 20 SMs: barely more than three blocks an SM, finished before the memory system is busy, and each pays its start and its end; one kernel of 16 384 blocks keeps every SM fed and ran at 185 GB/s.\n\nThe gaps come on top: in the traced run the 256 kernels spread over 2.09 ms, so the step lost more to launching than to running. The answer \"1\", same work, same time, is what a CPU's function calls would suggest; on a GPU a launch is a cost of its own, with a small kernel near its fixed cost.",
            tidy(small_ratio(), 2)
        ),
    )
    .hint("Divide the small kernels' total by the 20 steps, then by the large kernel's average.")
    .text(&format!(
        r#"
**Nsight Compute, and who may read the counters.** Without root, on laptopone:

```
{REFUSED}
```

The program ran; the profiler could not read the GPU's performance counters. The Profiling Guide's FAQ: "By default, NVIDIA drivers require elevated permissions to access GPU performance counters", and you "can either start profiling as root/using sudo, or by enabling non-admin profiling". NVIDIA's page on this error says why the default: the restriction came with a "Security Notice: NVIDIA Response to “Rendered Insecure: GPU Side Channel Attacks are Practical” - November 2018", for "driver versions 419.17+ on Windows or 418.43+ on Linux". laptopone's driver shows it in `/proc/driver/nvidia/params`: `RmProfilingAdminOnly: 1`, which the page says "reflects the state of the `NVreg_RestrictProfilingToAdminUsers` regkey".

**This course's author ran Nsight Compute with `sudo`**, because the driver restricts GPU performance counters to administrators by default: five short runs, each with `sudo -n` (so that it could never wait for a password), the toolkit's paths passed by hand since sudo drops the environment, and nothing else changed. Under `sudo`, `ncu` starts the profiled program itself as root, so the program can do anything root can: profile this way only programs you wrote and built yourself, from a folder only you can write to. The reports it writes belong to root until you `chown` them. NVIDIA's documented alternative is a module option: "To allow access for any user, create a file with the `.conf` extension containing options `nvidia NVreg_RestrictProfilingToAdminUsers=0` in `/etc/modprobe.d`", which may need the initrd rebuilt (`update-initramfs -u -k all` on Debian and Ubuntu) and "A reboot may be required". What it changes is in the name: "When `NVreg_RestrictProfilingToAdminUsers=0`, all non-admin users have full profiling access", every user of the machine and every process they run, which is what the 2018 notice restricted. The page also names a narrower grant, the `CAP_PERFMON` capability, "Starting in driver version R565". Neither is required, and neither was set up here: whether a laptop of your own should let every user read the counters is your choice; on a shared machine it is the administrator's. Everything else in this lesson, Nsight Systems, `nvidia-smi`, events and PyTorch's profiler, needs no root at all.

The runs, from a folder of their own (with `TMPDIR` pointed there, because Nsight Compute keeps a lock file per GPU in `TMPDIR` (the Profiling Guide), and a root-owned one in `/tmp` would block a later run by a normal user, its FAQ answers "Failed to open/create lock file" with "set TMPDIR to a different directory for which the current user has write permissions"):

```bash
sudo -n env PATH=$CUDA_ENV/bin:/usr/bin:/bin LD_LIBRARY_PATH=$CUDA_ENV/lib TMPDIR=$PWD/tmp \
  timeout 60 $CUDA_ENV/bin/ncu --set full --import-source yes --clock-control none -o layout ./prof layout
sudo -n chown $USER: layout.ncu-rep
ncu --import layout.ncu-rep --page details      # no root needed to read a report
```

```
{NCU_RUN}
```

`--set full` collects the full set of sections; without it, "the basic set is collected" (the CLI documentation). "44 passes": not all counters can be read at once, so "the kernel launch is replayed multiple times, with its accessible memory being saved and restored between subsequent passes" (Profiling Guide). The whole program took about 3.4 s under the profiler against 0.28 s alone, for two kernels of 1.5 and 0.28 ms. Two defaults change what you measure. Nsight Compute locks the GPU's clocks while it profiles (to the boost clock by default in this version: `ncu --help` on laptopone prints `--clock-control arg (=boost)`; before 2026.1 the default was the base clock), and "by default flushes all GPU caches before each replay pass". These runs passed `--clock-control none` so that durations are at the clocks the events of the last lesson saw (hence the warning, and the first kernel's 1.48 GHz before the clocks rose): between kernels profiled at different clocks compare cycles, not milliseconds, if they are bound by arithmetic; kernels bound by memory need profiling at the same clock, since their cycles grow with the clock while their time does not.
"#
    ))
    .text(&format!(
        r#"
**One kernel, section by section.** `moveAos` of the last lesson, `p[i].x += p[i].vx * dt` on 2²² particles of 32 bytes. The details page, from the top (rows and sections left out are marked …):

```
{AOS_ONE}
```

**Speed of Light** gives each unit's throughput as a share of its peak: DRAM 94%, the SMs 2%. The roofline the full set also draws (the Profiling Guide: arithmetic intensity against FLOP/s, with a "ridge point" between the memory-bound and compute-bound regions) is a chart for the GUI; on the console its section prints one line, that the kernel reached "close to 0%" of the FP32 peak: far left, under the slanted roof of *Coalescing, occupancy and other reasons a kernel is slow*. **Memory Workload Analysis**: 180 GB/s, against the 192 GB/s the last lesson computed from the memory clock and the bus width. And its rule names the cause in so many words: "only 4.0 of the 32 bytes transmitted per sector are utilized by each thread".

```
{AOS_TWO}
```

**Scheduler** and **Warp State**: of 8.17 warps a scheduler, 0.01 are ready in a cycle; each warp waits 907 cycles between instructions, nearly half of it "waiting for a scoreboard dependency on a L1TEX (local, global, surface, texture) operation", which is a load from memory. **Occupancy**: the limits by block, register and warp, theoretical 100%, achieved 68.6%. **Source Counters**: 88% of the sectors excessive. Every section agrees: the kernel moves memory as fast as the memory goes, and most of what it moves is not used.
"#
    ))
    .choice(
        "roof",
        "`moveAos` shows DRAM Throughput 94% and Compute (SM) Throughput 2%. What follows?",
        &[
            "It is at the memory roof, so it is as fast as it can be on this GPU",
            "The memory is busy moving bytes the kernel does not use: the kernel is at the roof of bytes moved, far below it in useful bytes, and a layout change can still make it about five times faster",
            "The SMs are idle, so more threads a block would speed it up",
            "The DRAM is nearly saturated, so the fix is a GPU with more bandwidth",
        ],
        1,
        "Speed of Light measures what the memory moved, not what the program needed. 94% of the DRAM's peak, and the tables say 4 of every 32 bytes are used. The structure of arrays moves the same useful bytes in 0.28 ms instead of 1.49, at the same 94% DRAM throughput: same roof, a fifth of the bytes.\n\nThe tempting first answer is the right reading of the same 94% for `moveSoa` or SAXPY, where every byte moved is used. More threads would not help: the scheduler section shows warps waiting on memory, not missing warps. And a faster memory would carry the same waste faster. Read the throughput and the efficiency together: a kernel near the roof with a low share of useful bytes is the easiest kind to fix.",
    )
    .text(&format!(
        r#"
**Before and after, from the counters.** The raw page prints chosen metrics by their names (the CLI documentation: "raw Show all collected metrics by kernel launch"); the Profiling Guide gives the ideal: "for warps with 32 active threads, with each thread accessing a single, aligned 32-bit value, the ratio would be 4". The command, and the lines used:

```bash
{RAW_CMD}
```

```
{RAW_LAYOUT}
```

Loads: 8 388 608 sectors in 262 144 requests, 32 a request, against 4 for the structure of arrays; stores the same. The last lesson's question is settled: DRAM read 134 230 144 bytes and wrote 133 946 752 for 4 194 304 particles, which is the 64 bytes a particle its model assumed, against 12 for the structure of arrays (50 196 224 bytes). And something the rule could not say: the L2 was asked for 4 200 152 sectors, one a particle, although the two loads touched 8 388 608. The load of `vx` found its sector in L1, brought by the load of `x` a moment before.

The second pair is the transpose through a shared tile, `[32][32]` against `[32][33]`. Its rule:

```
{TRANS_RULE}
```

```
{RAW_TRANS}
```

32.1 wavefronts for each shared-memory request, against 1.08 after padding: the 32-way conflict of *GPU memory: global, shared, registers*, counted. The duration went from 1.168 to 0.811 ms (the first at the first kernel's lower clock; warm, by events, the last lesson measured 1.088 and 0.814). And because the program was built with `-lineinfo`, the source page puts the counters on the line (`--import-source yes` stored the file in the report):

```bash
{SRC_CMD}
```

```
{SRC_RUN}
```

Line 71 writes the tile along a row, 1-way; line 75 reads it down a column, and its `LDS` is 32-way. The Profiling Guide defines the column: "Average N-way conflict in L1 per shared memory instruction. A 1-way access has no conflicts".
"#
    ))
    .about(
        "aosbytes",
        "From `moveAos`'s raw page: `dram__bytes_read.sum` 134 230 144 and `dram__bytes_write.sum` 133 946 752, for 4 194 304 particles that each need 12 useful bytes (x read and written, vx read). How many bytes did DRAM move a particle?",
        (aos_bytes() * 100.0).round() / 100.0,
        0.5,
        "bytes",
        &format!(
            "(134 230 144 + 133 946 752) ÷ 4 194 304 = {}: each particle's 32-byte structure crossed once in and once out, 64 bytes for 12 useful, a ratio of 5.3, which is also the ratio of the times (1.49 ms against 0.28). The structure of arrays moved 50 196 224 ÷ 4 194 304 = 12.0.\n\nThe tempting count is the sectors the loads touched, 8 388 608 × 32 bytes = 256 MiB, 64 bytes a particle for the reads alone: but the second load hit in L1, and DRAM saw each sector read once. The counters at different levels count different things; DRAM bytes are what the memory's bandwidth pays for.",
            tidy(aos_bytes(), 2)
        ),
    )
    .hint("Add the two byte counts and divide by the particles.")
    .text(&format!(
        r#"
**What else the last lesson left open.** *The scatter.* Against the gather at a stride of 8, which also touches 32 sectors a warp:

```
{RAW_COAL}
```

Same sectors a request, the same 134 MB read from DRAM, the same 11% hit rate in L2: the scatter does not move more bytes. It moves them at half the rate: DRAM Throughput 96.69% for the stride against 49.15% for the scatter, no unit near its limit (Mem Busy 43%), and its warps waiting on memory for 70.9% of their 1 206 cycles between instructions. So the cost is the time each scattered sector takes to arrive, not their number. Why DRAM serves scattered sectors more slowly is below what these counters show; neither the profiler nor this course settles it.

*Occupancy, achieved against theoretical.* `saxpyHeld` with 96 KB of shared memory: "Block Limit Shared Mem 1", theoretical 16.67%, the formula's one block of 8 warps; achieved 15.86%. Plain SAXPY in blocks of 256: limit 6 blocks by warps, theoretical 100%, as the formula said, and achieved 69.86%, with the rule's explanation of "warp scheduling overheads or workload imbalances". The formula is the ceiling; the counter is what the SM held on average. For SAXPY the missing 30 points cost nothing visible: DRAM Throughput 95.74%, 183.5 GB/s, the kernel lesson's 182 GB/s by events, at the roof. (One surprise in its launch section: "Shared Memory Configuration Size 8.19 KB" and "Block Limit Shared Mem 8" for a kernel that uses none: the driver chose a small shared-memory carveout, and 1.02 KB a block is reserved. It did not bind; warps bound first.)

*The split branch.* `branchy` sorted against interleaved: executed instructions 57 147 392 against 111 935 488, 1.96 times, with 16.34 active threads an instruction instead of 32: every warp ran both loops, as the masking model said. Elapsed cycles grew less, 813 918 to 1 486 487, 1.83 times, because the schedulers issued more instructions a cycle, 3.78 against 3.52 (issue slots busy 94% against 87%): the two loops' instructions kept the SM busier together than one loop alone. That is where "less than the sum" comes from; why the mix issues faster, these counters do not say.
"#
    ))
    .about(
        "held",
        "`saxpyHeld` reports Achieved Occupancy 15.86% on an SM of compute capability 8.6, with its theoretical one block of 256 threads. How many warps were active on an SM on average?",
        (held_warps() * 100.0).round() / 100.0,
        0.05,
        "warps",
        &format!(
            "15.86% of the SM's 48 warp slots = {} warps, against the 8 of one block. The SM held its one block nearly all the time; the small loss is the moments between one block finishing and the next starting. Theoretical occupancy comes from the launch and the limits, the formula of the last lesson; achieved occupancy is counted, \"sm__warps_active\" over the cycles.\n\nTaking 15.86% of 8 confuses the two: the percentage is of the SM's maximum, 48 warps on 8.6, not of the block.",
            tidy(held_warps(), 2)
        ),
    )
    .hint("Occupancy is a share of the SM's maximum warps.")
    .text(&format!(
        r#"
**In PyTorch.** *Where the time goes in a training step* used `torch.profiler` with a schedule, `record_function` and `key_averages().table(sort_by=...)`. Here the parts it did not: `profile_memory=True` ("track tensor memory allocation/deallocation", PyTorch 2.15's `torch.profiler` page), the sort keys, `export_chrome_trace`, the memory counters and cuDNN's benchmarking. The sort keys, from `table`'s docstring in the 2.15.0 wheel: "`cpu_time`, `cuda_time`, `xpu_time`, `cpu_time_total`, `cuda_time_total`, `xpu_time_total`, `cpu_memory_usage`, `cuda_memory_usage`, `xpu_memory_usage`, `self_cpu_memory_usage`, `self_cuda_memory_usage`, `self_xpu_memory_usage`, `count`" (the code replaces "cuda" with "device" before it sorts). `torchprof.py` (in the task) trains a small convolutional network on a batch of 128 images of 64 × 64 for a few steps; its tables, cut to six of fifteen columns:

```
{TORCH_TABLE}
```

`aten::convolution_backward` is the heaviest operator, the largest entry in the Self CUDA column, 83.7 ms of the three recorded steps; the rows with 0 in Self CUDA are its parents, which is why "CUDA total" overlaps and only Self adds up. `ProfilerStep*` appears twice: one row with CPU time and its children's GPU time, one with GPU time only, and the Self CUDA % column counts that second row too (83.654 ÷ 222.419 = 37.61%), so the percentages are not shares of kernel time alone. Sorted by `self_cuda_memory_usage`, the convolutions and the ReLUs, forward and backward, allocate most. `prof.export_chrome_trace("trace.json")` wrote 620 349 bytes: "Exports the collected trace in Chrome JSON format", the time line of the same steps to open in a trace viewer. Then the memory:

```
{TORCH_MEM}
```

`torch.cuda.max_memory_allocated` "Return[s] the maximum GPU memory occupied by tensors in bytes", 648 MiB; the allocator had reserved 1 118 MiB from the driver; `reset_peak_memory_stats` starts the peak again. And `torch.utils.bottleneck`, which older guides recommend, is gone: the 2.15.0 wheel has no such module, and the 2.15 documentation has no page for it.

**cuDNN's benchmarking.** `torch.backends.cudnn.benchmark`: "A bool that, if True, causes cuDNN to benchmark multiple convolution algorithms and select the fastest" (2.15 `torch.backends`); the Reproducibility notes add that this happens "When a cuDNN convolution is called with a new set of size parameters", and the fastest "will be used consistently during the rest of the process". So it costs once, at the first step with each shape. The first six steps, timed each with `torch.cuda.synchronize()`, five runs without and with it:

```
{BENCH_RUN}
```

Medians: the first step 338 ms without and 1 619 ms with; the sixth 58.8 and 56.1 ms. The first step without it is slow too, 338 ms against 59: the first-call costs that any timing must skip as warm-up. (The first line without benchmarking is the profiling run of the same script, whose timing comes before its profiler starts; the other nine are runs that only time.)
"#
    ))
    .about(
        "payback",
        &format!(
            "With the medians above, benchmarking costs {} − {} ms more in the first step and saves {} − {} ms in every later one. After about how many steps has it paid for itself?",
            tidy(FIRST_ON, 1),
            tidy(FIRST_OFF, 1),
            tidy(SIXTH_OFF, 1),
            tidy(SIXTH_ON, 1)
        ),
        payback().round(),
        30.0,
        "steps",
        &format!(
            "(1 619.1 − 338.2) ÷ (58.8 − 56.1) = 1 280.9 ÷ 2.7 ≈ {} steps, about half a minute of this training. A real run of thousands of steps with fixed shapes gains; a script that runs ten steps, or a model whose input shapes change every batch (each new shape is benchmarked again), loses. The Reproducibility notes add the other cost: \"the benchmark may select different algorithms on subsequent runs, even on the same machine\".\n\nThe tolerance is wide on purpose: a saving of 2.7 ms out of 58 is near the spread of the runs (the sixth step ranged 58.6 to 59.3 ms without), so the step count is good to about ±10%.",
            payback().round()
        ),
    )
    .hint("Extra cost once, divided by the saving each step.")
    .text(
        r#"
**A method.** In order, each step choosing the next tool by what the last one showed:

1. Time the whole step honestly (events or a synchronised clock, warm-up, five runs), and keep that number: every change is measured against it.
2. `nvidia-smi` while it runs: is the GPU busy at all, at what power and clock, and is anything throttling? Low utilisation means look at the CPU side; 100% means look inside the kernels.
3. The time line (Nsight Systems, or `torch.profiler`'s trace): gaps where the GPU idles and what the CPU does then; copies inside the loop; synchronisations such as `.item()` or a copy back each step; thousands of tiny kernels.
4. The heaviest kernel, in Nsight Compute: bound by what, by Speed of Light, and why, by the memory tables, warp states, occupancy and the source page.
5. One change, then step 1 again. Not three at once: you would not know which helped.

On a cluster the same tools exist under the centre's names. LUMI's GPUs are AMD's: "The LUMI-G hardware partition consists of 2978 nodes with 4 AMD MI250x GPUs" (its documentation), so NVIDIA's profilers do not apply there; its profiling pages name HPE Cray's CrayPat, with `perftools-lite-gpu` for "GPU kernel and data movement events profiling". SURF's documentation of Snellius could not be read for this lesson (its wiki asked for a login), so its tools are not named here: look them up there. And Slurm itself can account a job's GPU use: its `slurm.conf` documentation (26.11 on its site; laptopone's Slurm is 25.11.2) says "Setting gres/gpu will also set gres/gpumem and gres/gpuutil" in `AccountingStorageTRES`, and the TRES page of 26.11 (not that of 25.11) adds that "these are reported per job/step via sacct and are not aggregated by sreport", with "sacct can be used to view the TRES of each job by adding "tres" to the --format option". Whether a cluster collects them is its administrators' choice; `sacct` shows them when it does.
"#,
    )
    .figure(
        fig("prof-method"),
        "A model of a slow training step on laptopone with three faults hidden in it. Pick a tool and press Run: the card shows what that tool would show for this step. The cards are written for this figure, in the form of the real outputs above; they are not the output of a run. When a card gives evidence of a fault, pick the fault and press Name: a fault counts as found only if it is there and a tool you ran showed it. Six runs or more and the Run button starts the step again.",
    )
    .goal(
        "method",
        "Find all three faults in at most five tool runs.",
        fig("prof-method"),
        "found=3&within=1",
        "Two runs are enough. Nsight Systems shows the GPU idle at the start of each step while the CPU sits in the DataLoader (a starved GPU), and a 4-byte copy back with a synchronisation at the end of each step (`.item()`); `torch.profiler` shows the same two from the operator side. Nsight Compute on the heaviest kernel, `gather_rows`, shows 32 sectors a request and the rule's \"only 4.0 of the 32 bytes\": uncoalesced loads.\n\n`nvidia-smi` is a fine first look and finds none of them: it says the GPU idles about a third of the time and rules out throttling, not why. The memory statistics answer a different question. Batch size, occupancy and throttling are not faults of this step: naming them without evidence is the guessing the method exists to stop.",
    )
    .hint("Start with a tool that shows the whole step on a time line; then look inside the heaviest kernel.")
    .task(&format!(
        r#"
Run it yourself on laptopone, with the toolkit of *Writing and launching a kernel* (its `~/cuda/env.sh`; the course's own runs used a folder of their own, which is why the paths in the output differ). Save the five files.

`prof.cu`:

```cpp
{PROF_CU}
```

`step.cu`:

```cpp
{STEP_CU}
```

`torchprof.py`:

```python
{TORCHPROF_PY}
```

`watch2.sh` (and `watch.sh`, above):

```bash
{WATCH2_SH}
```

Then:

```bash
{TASK_CMDS}
```

The `sudo` lines are the only ones that need root, and only while the driver restricts the counters (`grep RmProfilingAdminOnly /proc/driver/nvidia/params` prints 1); if you would rather not use sudo, skip them and the two `ncu --import` lines after them, and take the `ncu` numbers from the outputs above; everything else runs as yourself. `-n` makes sudo fail instead of asking for a password: drop it to be asked. Afterwards delete the reports (`*.ncu-rep`, `*.nsys-rep`, `*.sqlite`, `trace.json`, the `tmp` folder: its lock files belong to root, so `sudo rm -r tmp`). Write down: the `dmon` lines of both programs; the two versions' times alone and under nsys; for each `ncu` pair the number the repair changed; and your own payback for `cudnn.benchmark`. Then change one thing and predict before you run: a stride of 2 in `prof coal`, `step slow` with 64 pieces instead of 256, the network's batch at 32. The programs need about 1.5 GB of the GPU's memory as `nvidia-smi` counts it (PyTorch alone reserved 1 118 MiB, and the context comes on top); on 2 GB, halve the batch of `torchprof.py`. laptoptwo's MX150 cannot run CUDA 13 programs, and laptopthree and the Mac have no Nvidia GPU: there, read the outputs above.
"#
    ))
    .text(
        r#"
**What you can do now**

- Time a kernel with events or a synchronised clock, and say what a reading of nearly zero or `cudaErrorNotReady` means.
- Read `nvidia-smi`'s utilisation as the share of time a kernel runs, and its power, clocks and clock-event reasons for throttling on a laptop.
- Profile a program with Nsight Systems without root, read `nsys stats` and `nsys analyze`, and find idle gaps, copies inside the loop and tiny kernels.
- Profile one kernel with Nsight Compute, knowing why it needs elevated rights and what the alternatives change, and read its sections from Speed of Light to the source line.
- Confirm or refute a cause with counters: sectors a request, DRAM bytes, bank conflicts, achieved occupancy, instructions and their threads.
- Profile a PyTorch step with `torch.profiler`, its memory counters and `cudnn.benchmark`, and know what each costs.
- Follow a method: the whole step, the time line, the heaviest kernel, one change, a re-measure.

Next: Mixed precision and tensor cores. Fewer bits, and the hardware built for them.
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

/// Whether `want` is the whole number `have`.
fn is(want: &str, have: u64) -> bool {
    want.parse::<u64>().is_ok_and(|w| w == have)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

// Timers around asynchronous launches.

/// The kernels of the timer's program: name and length in ms.
const KERNELS: [(&str, f64); 3] = [("A", 3.0), ("B", 5.0), ("C", 2.0)];
/// What one CUDA call costs the host, in ms (the model's 5 µs).
const CALL: f64 = 0.005;

/// What one run of the timer's program gives.
#[derive(Clone, Debug, PartialEq)]
struct Reading {
    /// Each kernel's start and end on the GPU, in ms.
    kernels: [(f64, f64); 3],
    /// Host times at which the start and the stop were taken.
    host: (f64, f64),
    /// GPU times of the start and stop events, when events are used.
    stamps: Option<(f64, f64)>,
    /// The reading, or `None` when it cannot be had.
    value: Option<f64>,
    /// What went wrong when there is no reading.
    why: &'static str,
}

/// A host clock or events around three launches.
#[derive(Clone, Debug)]
pub struct Timer {
    events: bool,
    start: u32,
    stop: u32,
    sync: bool,
    host_b: bool,
    event_b: bool,
}

impl Timer {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            events: spec.flag("events"),
            start: stop(spec.number("start", 0.0), 0, 3),
            stop: stop(spec.number("stop", 3.0), 0, 3),
            sync: spec.flag("sync"),
            host_b: false,
            event_b: false,
        }
    }

    /// The program as the host runs it, with the GPU's queue beside it.
    fn run(&self) -> Reading {
        let mut t = 0.0_f64;
        let mut free = 0.0_f64;
        let mut kernels = [(0.0, 0.0); 3];
        let (mut h0, mut h1) = (0.0, 0.0);
        let (mut e0, mut e1) = (0.0, 0.0);
        let mut ready = true;
        for p in 0..=3 {
            if p == self.start {
                if self.events {
                    e0 = t.max(free);
                    h0 = t;
                    t += CALL;
                } else {
                    if self.sync {
                        t = t.max(free);
                    }
                    h0 = t;
                }
            }
            if p == self.stop {
                if self.events {
                    e1 = t.max(free);
                    t += CALL;
                    if self.sync {
                        t = t.max(e1);
                    } else {
                        ready = t >= e1;
                    }
                    h1 = t;
                } else {
                    if self.sync {
                        t = t.max(free);
                    }
                    h1 = t;
                }
            }
            if p < 3 {
                t += CALL;
                let begin = t.max(free);
                let end = begin + KERNELS[p as usize].1;
                kernels[p as usize] = (begin, end);
                free = end;
            }
        }
        let stamps = self.events.then_some((e0, e1));
        let (value, why) = if self.stop < self.start {
            (None, "the stop comes before the start")
        } else if self.events && !ready {
            (
                None,
                "cudaErrorNotReady: the GPU has not reached the stop event",
            )
        } else if self.events {
            (Some(e1 - e0), "")
        } else {
            (Some(h1 - h0), "")
        };
        Reading {
            kernels,
            host: (h0, h1),
            stamps,
            value,
            why,
        }
    }

    /// The GPU time of the kernels between the start and the stop.
    fn truth(&self) -> f64 {
        (self.start..self.stop.max(self.start))
            .map(|k| KERNELS[k as usize].1)
            .sum()
    }

    /// Whether the reading is the kernels' time, within 1% and a call.
    fn right(&self) -> bool {
        let truth = self.truth();
        self.run()
            .value
            .is_some_and(|v| truth > 0.0 && (v - truth).abs() <= truth * 0.01 + 2.0 * CALL)
    }

    /// A reading of almost nothing for at least a millisecond of work.
    fn zero(&self) -> bool {
        self.truth() >= 1.0 && self.run().value.is_some_and(|v| v < 0.1)
    }

    fn note(&mut self) {
        if self.start == 1 && self.stop == 2 && self.right() {
            if self.events {
                self.event_b = true;
            } else {
                self.host_b = true;
            }
        }
    }

    /// The program's lines as they now stand.
    fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for p in 0..=3 {
            for (here, which) in [(self.start, "start"), (self.stop, "stop")] {
                if p != here {
                    continue;
                }
                if self.events {
                    out.push(format!("cudaEventRecord({which});"));
                    if which == "stop" {
                        if self.sync {
                            out.push("cudaEventSynchronize(stop);".to_owned());
                        }
                        out.push("cudaEventElapsedTime(&ms, start, stop);".to_owned());
                    }
                } else {
                    if self.sync {
                        out.push("cudaDeviceSynchronize();".to_owned());
                    }
                    let name = if which == "start" { "t0" } else { "t1" };
                    out.push(format!("{name} = clock();"));
                }
            }
            if p < 3 {
                let (name, ms) = KERNELS[p as usize];
                out.push(format!("kernel{name}<<<...>>>();   // {ms} ms"));
            }
        }
        out
    }
}

impl Figure for Timer {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = self.run();
        svg.rect((4.0, 4.0, 392.0, 152.0), 6.0, "lf-box");
        for (i, line) in self.lines().iter().enumerate() {
            let class = if line.starts_with("kernel") {
                "lf-small lf-mono"
            } else {
                "lf-small lf-mono lf-accent"
            };
            svg.text((14.0, 22.0 + i as f64 * 16.5), class, line);
        }
        let end = run
            .kernels
            .iter()
            .map(|k| k.1)
            .fold(run.host.1, f64::max)
            .max(10.5);
        let (x0, w) = (60.0, 326.0);
        let x = |ms: f64| x0 + ms / end * w;
        svg.text((8.0, 186.0), "lf-small lf-bold", "host");
        svg.text((8.0, 236.0), "lf-small lf-bold", "GPU");
        svg.line((x0, 182.0), (x0 + w, 182.0), "lf-rule");
        svg.line((x0, 232.0), (x0 + w, 232.0), "lf-rule");
        for (i, &(begin, finish)) in run.kernels.iter().enumerate() {
            let class = match i {
                0 => "lf-c1",
                1 => "lf-c2",
                _ => "lf-c3",
            };
            svg.rect((x(begin), 218.0, x(finish) - x(begin), 28.0), 3.0, class);
            svg.text(
                ((x(begin) + x(finish)) / 2.0, 237.0),
                "lf-mid lf-small",
                KERNELS[i].0,
            );
        }
        for (at, name) in [(run.host.0, "t0"), (run.host.1, "t1")] {
            if self.events && name == "t0" {
                continue;
            }
            svg.line((x(at), 170.0), (x(at), 196.0), "lf-accent-line");
            let label = if self.events { "read" } else { name };
            let shift = if name == "t0" { -4.0 } else { 4.0 };
            let class = if name == "t0" {
                "lf-end lf-small"
            } else {
                "lf-small"
            };
            svg.text((x(at) + shift, 206.0), class, label);
        }
        if let Some((s0, s1)) = run.stamps {
            for (at, name, shift, class) in [
                (s0, "start", -4.0, "lf-end lf-small"),
                (s1, "stop", 4.0, "lf-small"),
            ] {
                svg.line((x(at), 212.0), (x(at), 254.0), "lf-accent-line lf-dash");
                svg.text((x(at) + shift, 266.0), class, name);
            }
        }
        svg.text(
            (x0, 284.0),
            "lf-small lf-muted",
            &format!("0 to {} ms", tidy(end, 1)),
        );
        let verdict = match run.value {
            None => run.why.to_owned(),
            Some(v) => format!(
                "reads {} ms; the kernels between take {} ms",
                tidy(v, 3),
                tidy(self.truth(), 3)
            ),
        };
        svg.text((8.0, 306.0), "lf-small lf-bold", &verdict);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let place = |p: u32| match p {
            0 => "before A",
            1 => "between A and B",
            2 => "between B and C",
            _ => "after C",
        };
        vec![
            pick(
                "timer",
                "Timer",
                &["host clock", "events"],
                usize::from(self.events),
            ),
            slider(
                "start",
                "Start",
                (0.0, 3.0, 1.0),
                f64::from(self.start),
                place(self.start),
            ),
            slider(
                "stop",
                "Stop",
                (0.0, 3.0, 1.0),
                f64::from(self.stop),
                place(self.stop),
            ),
            toggle("sync", "Wait for the GPU before reading", self.sync),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(t) = action.picked("timer") {
            self.events = t == 1;
        }
        if let Some(v) = action.set("start") {
            self.start = stop(v, 0, 3);
        }
        if let Some(v) = action.set("stop") {
            self.stop = stop(v, 0, 3);
        }
        if action.pressed() == Some("sync") {
            self.sync = !self.sync;
        }
        self.note();
    }

    fn readout(&self) -> String {
        let run = self.run();
        let timer = if self.events {
            "Events"
        } else {
            "The host clock"
        };
        let wait = if self.sync {
            "waiting for the GPU before reading"
        } else {
            "without waiting for the GPU"
        };
        let ways = usize::from(self.host_b) + usize::from(self.event_b);
        match run.value {
            None => format!(
                "{timer}, {wait}, give no reading: {}; kernel B timed right {} of 2 ways so far.",
                run.why, ways
            ),
            Some(v) => format!(
                "{timer}, {wait}, read {} ms for kernels that take {} ms on the GPU; kernel B timed right {} of 2 ways so far.",
                tidy(v, 3),
                tidy(self.truth(), 3),
                ways
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "ways" => is(value, u64::from(self.host_b) + u64::from(self.event_b)),
            "zero" => flag(value, self.zero()),
            _ => false,
        })
    }
}

// Utilisation against capacity.

/// The window drawn, in µs.
const WINDOW: f64 = 5000.0;
/// SMs on laptopone's GPU.
const SMS: u32 = 20;

/// Kernels with gaps, on some of 20 SMs.
#[derive(Clone, Debug)]
pub struct Util {
    kernel: u32,
    gap: u32,
    sms: u32,
}

impl Util {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            kernel: stop(spec.number("kernel", 500.0), 50, 2000),
            gap: stop(spec.number("gap", 500.0), 0, 2000),
            sms: stop(spec.number("sms", 20.0), 1, SMS),
        }
    }

    /// The share of time a kernel runs, in percent: nvidia-smi's utilisation.
    fn util(&self) -> f64 {
        100.0 * f64::from(self.kernel) / f64::from(self.kernel + self.gap)
    }

    /// The model's share of capacity, in percent.
    fn capacity(&self) -> f64 {
        self.util() * f64::from(self.sms) / f64::from(SMS)
    }
}

impl Figure for Util {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, w, y0, row) = (52.0, 340.0, 12.0, 9.0);
        let x = |us: f64| x0 + us / WINDOW * w;
        svg.rect((x0, y0, w, row * f64::from(SMS)), 2.0, "lf-box");
        for sm in 0..SMS {
            let y = y0 + f64::from(sm) * row;
            if sm % 5 == 0 {
                svg.text((x0 - 6.0, y + 8.0), "lf-end lf-small", &format!("SM {sm}"));
            }
            if sm >= self.sms {
                continue;
            }
            if self.gap == 0 {
                svg.rect((x0, y + 1.0, w, row - 2.0), 1.0, "lf-c2");
                continue;
            }
            let period = f64::from(self.kernel + self.gap);
            let mut at = 0.0;
            while at < WINDOW {
                let end = (at + f64::from(self.kernel)).min(WINDOW);
                svg.rect((x(at), y + 1.0, x(end) - x(at), row - 2.0), 1.0, "lf-c2");
                at += period;
            }
        }
        let base = y0 + row * f64::from(SMS);
        svg.text((x0, base + 16.0), "lf-small lf-muted", "0");
        svg.text((x0 + w, base + 16.0), "lf-end lf-small lf-muted", "5 ms");
        svg.text(
            (8.0, base + 44.0),
            "lf-text",
            &format!("nvidia-smi utilisation: {}%", tidy(self.util(), 1)),
        );
        svg.text(
            (8.0, base + 66.0),
            "lf-text",
            &format!(
                "share of capacity used (model): {}%",
                tidy(self.capacity(), 1)
            ),
        );
        svg.text(
            (8.0, base + 88.0),
            "lf-small lf-muted",
            &format!(
                "{} µs kernels, {} µs gaps, {} of 20 SMs",
                self.kernel, self.gap, self.sms
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "kernel",
                "Kernel length",
                (50.0, 2000.0, 50.0),
                f64::from(self.kernel),
                format!("{} µs", self.kernel),
            ),
            slider(
                "gap",
                "Gap",
                (0.0, 2000.0, 50.0),
                f64::from(self.gap),
                format!("{} µs", self.gap),
            ),
            slider(
                "sms",
                "SMs a kernel uses",
                (1.0, 20.0, 1.0),
                f64::from(self.sms),
                format!("{} of 20", self.sms),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("kernel") {
            self.kernel = stop(v, 50, 2000);
        }
        if let Some(v) = action.set("gap") {
            self.gap = stop(v, 0, 2000);
        }
        if let Some(v) = action.set("sms") {
            self.sms = stop(v, 1, SMS);
        }
    }

    fn readout(&self) -> String {
        format!(
            "Kernels of {} µs with gaps of {} µs on {} of 20 SMs: nvidia-smi would read {}% utilisation, while the model's share of the GPU's capacity used is {}%.",
            self.kernel,
            self.gap,
            self.sms,
            tidy(self.util(), 1),
            tidy(self.capacity(), 1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "full" => flag(value, self.gap == 0 && self.capacity() <= 10.0),
            "half" => flag(value, self.gap > 0 && self.kernel == self.gap),
            _ => false,
        })
    }
}

// A time line of one step.

/// The rows of a time line.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Cpu,
    Api,
    Kernel,
    Copy,
}

/// One bar: its row, start and end in µs, and its label.
type Bar = (Row, f64, f64, &'static str);

const PROGRAMS: [&str; 3] = ["copy", "tiny", "loader"];
const CAUSES: [&str; 5] = [
    "not named",
    "a copy inside the loop",
    "many tiny kernels",
    "the GPU waits for the CPU",
    "nothing: the GPU is busy",
];
/// The cause of each program, an index of `CAUSES`.
const CAUSE_OF: [usize; 3] = [1, 2, 3];
/// The tiny program: kernels, their length and the launch interval, in µs.
const TINY: (usize, f64, f64) = (256, 2.5, 8.2);

/// The bars of one step of `program`.
fn bars(program: usize) -> Vec<Bar> {
    match program {
        0 => vec![
            (Row::Api, 0.0, 2560.0, "cudaMemcpy"),
            (Row::Copy, 20.0, 2560.0, "16 MiB in, pageable"),
            (Row::Api, 2565.0, 2575.0, ""),
            (Row::Kernel, 2575.0, 2847.0, ""),
            (Row::Kernel, 2852.0, 3342.0, "total"),
            (Row::Api, 2580.0, 3350.0, "cudaMemcpy"),
            (Row::Copy, 3345.0, 3352.0, ""),
            (Row::Cpu, 3352.0, 3360.0, ""),
        ],
        1 => {
            let (n, len, every) = TINY;
            let mut out = Vec::new();
            for i in 0..n {
                let at = i as f64 * every;
                out.push((Row::Kernel, at + 1.0, at + 1.0 + len, ""));
            }
            let end = n as f64 * every;
            out.push((Row::Api, 0.0, end, "256 x cudaLaunchKernel"));
            out.push((Row::Kernel, end + 5.0, end + 495.0, "total"));
            out.push((Row::Api, end, end + 500.0, "cudaMemcpy"));
            out
        }
        _ => vec![
            (Row::Cpu, 0.0, 6000.0, "prepare the batch (Python)"),
            (Row::Api, 6000.0, 6020.0, ""),
            (Row::Copy, 6020.0, 6650.0, "4 MiB"),
            (Row::Api, 6020.0, 6040.0, ""),
            (Row::Kernel, 6650.0, 9150.0, "kernels"),
            (Row::Api, 6040.0, 9160.0, "synchronize"),
        ],
    }
}

/// Union length of `row`'s bars in `bars`.
fn busy(bars: &[Bar], rows: &[Row]) -> f64 {
    let mut spans: Vec<(f64, f64)> = bars
        .iter()
        .filter(|b| rows.contains(&b.0))
        .map(|b| (b.1, b.2))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut total = 0.0;
    let mut cur: Option<(f64, f64)> = None;
    for (s, e) in spans {
        match cur {
            Some((cs, ce)) if s <= ce => cur = Some((cs, ce.max(e))),
            Some((cs, ce)) => {
                total += ce - cs;
                cur = Some((s, e));
            }
            None => cur = Some((s, e)),
        }
    }
    if let Some((cs, ce)) = cur {
        total += ce - cs;
    }
    total
}

fn span(bars: &[Bar]) -> f64 {
    bars.iter().map(|b| b.2).fold(0.0, f64::max)
}

/// Three programs to diagnose from their time lines.
#[derive(Clone, Debug)]
pub struct Timeline {
    at: usize,
    named: [usize; 3],
    done: [bool; 3],
}

impl Timeline {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            at: stop(spec.number("program", 0.0), 0, 2) as usize,
            named: [0; 3],
            done: [false; 3],
        }
    }
}

impl Figure for Timeline {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let bars = bars(self.at);
        let end = span(&bars);
        let (x0, w) = (78.0, 314.0);
        let x = |us: f64| x0 + us / end * w;
        let rows = [
            (Row::Cpu, "CPU thread"),
            (Row::Api, "CUDA API"),
            (Row::Kernel, "kernels"),
            (Row::Copy, "copies"),
        ];
        for (i, (row, name)) in rows.iter().enumerate() {
            let y = 14.0 + i as f64 * 40.0;
            svg.text((8.0, y + 20.0), "lf-small lf-bold", name);
            svg.rect((x0, y, w, 30.0), 2.0, "lf-soft");
            for bar in bars.iter().filter(|b| b.0 == *row) {
                let class = match row {
                    Row::Cpu => "lf-c4",
                    Row::Api => "lf-c1",
                    Row::Kernel => "lf-c2",
                    Row::Copy => "lf-c3",
                };
                let width = (x(bar.2) - x(bar.1)).max(0.6);
                svg.rect((x(bar.1), y + 3.0, width, 24.0), 1.0, class);
                if !bar.3.is_empty() && width > 60.0 {
                    svg.text(
                        ((x(bar.1) + x(bar.2)) / 2.0, y + 19.0),
                        "lf-mid lf-small",
                        bar.3,
                    );
                }
            }
        }
        svg.text((x0, 186.0), "lf-small lf-muted", "0");
        svg.text(
            (x0 + w, 186.0),
            "lf-end lf-small lf-muted",
            &format!("{} ms", tidy(end / 1000.0, 2)),
        );
        let cause = CAUSES[self.named[self.at]];
        svg.text(
            (8.0, 212.0),
            "lf-small",
            &format!("program \"{}\", your cause: {}", PROGRAMS[self.at], cause),
        );
        let found = self.done.iter().filter(|d| **d).count();
        let mark = if self.done[self.at] {
            "right"
        } else if self.named[self.at] > 0 {
            "not right, or not checked"
        } else {
            "not named"
        };
        svg.text(
            (8.0, 234.0),
            "lf-small lf-bold",
            &format!("{mark}; {found} of 3 diagnosed"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("program", "Program", &PROGRAMS, self.at),
            pick("cause", "Cause", &CAUSES, self.named[self.at]),
            button("check", "Check", self.named[self.at] > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(p) = action.picked("program") {
            self.at = p.min(2);
        }
        if let Some(c) = action.picked("cause") {
            self.named[self.at] = c.min(CAUSES.len() - 1);
        }
        if action.pressed() == Some("check") && self.named[self.at] == CAUSE_OF[self.at] {
            self.done[self.at] = true;
        }
    }

    fn readout(&self) -> String {
        let bars = bars(self.at);
        let end = span(&bars);
        let gpu = busy(&bars, &[Row::Kernel, Row::Copy]);
        let kernels = busy(&bars, &[Row::Kernel]);
        format!(
            "Program {} takes {} ms a step; the GPU runs a kernel or a copy {}% of it, a kernel {}%; {} of 3 diagnosed.",
            PROGRAMS[self.at],
            tidy(end / 1000.0, 2),
            tidy(100.0 * gpu / end, 0),
            tidy(100.0 * kernels / end, 0),
            self.done.iter().filter(|d| **d).count()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "diagnosed" => is(value, self.done.iter().filter(|d| **d).count() as u64),
            _ => false,
        })
    }
}

// The method: which tool next.

const TOOLS: [&str; 5] = [
    "nvidia-smi",
    "Nsight Systems",
    "Nsight Compute",
    "torch.profiler",
    "memory stats",
];
const FAULTS: [&str; 7] = [
    "(none)",
    "the loader starves the GPU",
    ".item() syncs every step",
    "uncoalesced loads",
    "batch too small",
    "power or heat throttling",
    "low occupancy",
];
/// The faults that are there, as indexes of `FAULTS`, with a short name each.
const PRESENT: [usize; 3] = [1, 2, 3];
const SHORT: [&str; 3] = ["loader starves GPU", ".item() sync", "uncoalesced loads"];
/// Runs allowed for the goal.
const RUNS: u32 = 5;

/// What each tool shows of this step, and the faults it gives evidence of.
fn card(tool: usize) -> ([&'static str; 4], &'static [usize]) {
    match tool {
        0 => (
            [
                "dmon over a minute: sm 58 to 66%, mem 41%",
                "power 38 W of a 60 W limit, 61 °C, 1 950 MHz",
                "sw_power_cap and thermal reasons: Not Active",
                "the GPU idles about a third of the time; not why",
            ],
            &[],
        ),
        1 => (
            [
                "each 18 ms step: GPU idle for its first 6 ms",
                "meanwhile the CPU thread is in DataLoader __next__",
                "each step ends: 4 bytes Device-to-Host, then a sync",
                "heaviest kernel: gather_rows, 5.1 ms a step",
            ],
            &[1, 2],
        ),
        2 => (
            [
                "gather_rows: DRAM Throughput 93%, 5.1 ms",
                "global loads: 32 sectors a request",
                "rule: only 4.0 of the 32 bytes per sector used",
                "Achieved Occupancy 88% of a theoretical 100%",
            ],
            &[3],
        ),
        3 => (
            [
                "by cpu_time_total: DataLoader __next__, 6.2 ms a step",
                "aten::item, then aten::_local_scalar_dense each step",
                "by cuda_time_total: gather_rows, 5.1 ms a step",
                "peak allocated memory: 1.1 GB",
            ],
            &[1, 2],
        ),
        _ => (
            [
                "max_memory_allocated: 1.1 GiB of 4 GiB",
                "memory_summary: 0 OOMs, 0 cudaMalloc retries",
                "nothing about time",
                "",
            ],
            &[],
        ),
    }
}

/// A slow step with three faults, and the tools to find them.
#[derive(Clone, Debug)]
pub struct Method {
    tool: usize,
    fault: usize,
    runs: u32,
    shown: Option<usize>,
    evidence: [bool; 7],
    found: [bool; 7],
    wrong: u32,
}

impl Method {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            tool: stop(spec.number("tool", 0.0), 0, 4) as usize,
            fault: 0,
            runs: 0,
            shown: None,
            evidence: [false; 7],
            found: [false; 7],
            wrong: 0,
        }
    }

    fn found(&self) -> usize {
        PRESENT.iter().filter(|&&f| self.found[f]).count()
    }

    fn over(&self) -> bool {
        self.runs > RUNS && self.found() < 3
    }
}

impl Figure for Method {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.rect((4.0, 4.0, 392.0, 118.0), 6.0, "lf-box");
        match self.shown {
            None => {
                svg.text(
                    (14.0, 30.0),
                    "lf-small lf-muted",
                    "a training step of 18 ms: run a tool to see it",
                );
            }
            Some(tool) => {
                svg.text((14.0, 26.0), "lf-small lf-bold", TOOLS[tool]);
                for (i, line) in card(tool).0.iter().enumerate() {
                    svg.text((14.0, 48.0 + i as f64 * 19.0), "lf-small", line);
                }
            }
        }
        for (i, &f) in PRESENT.iter().enumerate() {
            let x = 4.0 + i as f64 * 132.0;
            let (class, word) = if self.found[f] {
                ("lf-fill-good", SHORT[i])
            } else {
                ("lf-box", "hidden")
            };
            svg.rect((x, 136.0, 124.0, 44.0), 4.0, class);
            svg.text(
                (x + 62.0, 152.0),
                "lf-mid lf-small lf-bold",
                &format!("fault {}", i + 1),
            );
            svg.text((x + 62.0, 170.0), "lf-mid lf-small", word);
        }
        svg.text(
            (8.0, 206.0),
            "lf-small",
            &format!(
                "tool runs: {} (goal: at most {}); wrong names: {}",
                self.runs, RUNS, self.wrong
            ),
        );
        svg.text(
            (8.0, 228.0),
            "lf-small lf-muted",
            &format!("to name: {}", FAULTS[self.fault]),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("tool", "Tool", &TOOLS, self.tool),
            button("run", if self.over() { "Start again" } else { "Run" }, true),
            pick("fault", "Fault", &FAULTS, self.fault),
            button("name", "Name", self.fault > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(t) = action.picked("tool") {
            self.tool = t.min(TOOLS.len() - 1);
        }
        if let Some(f) = action.picked("fault") {
            self.fault = f.min(FAULTS.len() - 1);
        }
        match action.pressed() {
            Some("run") if self.over() => {
                *self = Self {
                    tool: self.tool,
                    ..Self::new(&FigureSpec::default())
                };
            }
            Some("run") => {
                self.runs += 1;
                self.shown = Some(self.tool);
                for &f in card(self.tool).1 {
                    self.evidence[f] = true;
                }
            }
            Some("name") if self.fault > 0 => {
                if PRESENT.contains(&self.fault) && self.evidence[self.fault] {
                    self.found[self.fault] = true;
                } else if !self.found[self.fault] {
                    self.wrong += 1;
                }
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let shown = self.shown.map_or("no tool yet".to_owned(), |t| {
            format!("the card of {}", TOOLS[t])
        });
        format!(
            "{} of 3 faults found in {} tool runs, with {} wrong names; showing {}.",
            self.found(),
            self.runs,
            self.wrong,
            shown
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "found" => is(value, self.found() as u64),
            "within" => flag(value, self.found() == 3 && self.runs <= RUNS),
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

    #[test]
    fn the_lesson_holds_together() {
        let lesson = profiling();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 9);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let numbers = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!(numbers, 4);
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
        }
        for step in steps {
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("prof-"), "{}", spec.id);
                let f = figure(spec).unwrap();
                let (w, h) = f.size();
                assert!(w <= 400 && h <= 340, "{}", spec.id);
                assert!(f.controls().len() <= 4, "{}", spec.id);
                assert!(f.readout().ends_with('.'), "{}", spec.id);
            }
        }
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{} {}", q.prompt, q.explain),
            })
            .collect();
        assert!(!all.contains('—'), "an em dash");
        assert!(!all.contains("/home/"), "a home path");
        assert!(!all.contains("bobby"), "a user name");
        assert!(!all.contains("100.69"), "an address");
        assert!(all.contains("Next: Mixed precision and tensor cores."));
        assert!(!all.contains("@@"), "a placeholder left");
    }

    #[test]
    fn the_numbers_are_the_runs() {
        assert!((aos_bytes() - 63.94).abs() < 0.01);
        assert!((held_warps() - 7.61).abs() < 0.01);
        assert!((small_ratio() - 2.33).abs() < 0.01);
        assert!((payback() - 474.4).abs() < 0.5);
        // The quoted outputs hold the numbers the constants carry.
        assert!(RAW_LAYOUT.contains("134230144") && RAW_LAYOUT.contains("133946752"));
        assert!(NSYS_SLOW.contains("12699699") && NSYS_FAST.contains("272327.6"));
        assert!(BENCH_RUN.contains("1619.1") && BENCH_RUN.contains("338.2"));
        // The medians of the five runs are the constants.
        let median = |on: bool, col: usize| {
            let mut v: Vec<f64> = BENCH_RUN
                .lines()
                .filter(|l| l.contains(if on { "True" } else { "False" }))
                .map(|l| {
                    l.split(": ")
                        .nth(1)
                        .unwrap()
                        .split(' ')
                        .nth(col)
                        .unwrap()
                        .parse()
                        .unwrap()
                })
                .collect();
            v.sort_by(f64::total_cmp);
            v[2]
        };
        assert_eq!(median(false, 0), FIRST_OFF);
        assert_eq!(median(true, 0), FIRST_ON);
        assert_eq!(median(false, 5), SIXTH_OFF);
        assert_eq!(median(true, 5), SIXTH_ON);
        let mut slow: Vec<f64> = STEP_RUN
            .lines()
            .filter(|l| l.starts_with("slow"))
            .map(|l| {
                l.split(" in ")
                    .nth(1)
                    .unwrap()
                    .trim_end_matches(" ms")
                    .parse()
                    .unwrap()
            })
            .collect();
        slow.sort_by(f64::total_cmp);
        assert_eq!(slow[2], 78.1);
    }

    #[test]
    fn events_and_clocks_read_as_the_runtime_says() {
        let mut t = Timer::new(&fig("prof-timer"));
        // Host clock around everything, no sync: the launch calls only.
        let r = t.run();
        assert!((r.value.unwrap() - 3.0 * CALL).abs() < 1e-9);
        assert!(t.zero());
        // Kernel B with the host clock, synchronised.
        t.act(&set("start", 1.0));
        t.act(&set("stop", 2.0));
        assert!(!t.right());
        t.act(&press("sync"));
        assert!(t.right());
        assert!((t.run().value.unwrap() - (5.0 + CALL)).abs() < 1e-9);
        assert!(!t.reached("ways=2") && t.reached("ways=1"));
        // Events without waiting: not ready.
        t.act(&choose("timer", 1));
        t.act(&press("sync"));
        assert_eq!(t.run().value, None);
        assert!(t.run().why.contains("NotReady"));
        t.act(&press("sync"));
        assert!((t.run().value.unwrap() - 5.0).abs() < 1e-9);
        assert!(t.reached("ways=2"));
        // B queues behind A; C waits for the host, which waited for B.
        let k = t.run().kernels;
        assert!((k[1].0 - k[0].1).abs() < 1e-9);
        assert!((k[2].0 - k[1].1 - CALL).abs() < 1e-9);
        // A stop before the start reads nothing.
        t.act(&set("start", 3.0));
        t.act(&set("stop", 0.0));
        assert_eq!(t.run().value, None);
        assert!(t.draw().contains("cudaEventRecord(start);"));
    }

    #[test]
    fn a_synchronised_start_waits_for_a() {
        let mut t = Timer::new(&fig("prof-timer").set("start", 1).set("stop", 2));
        t.act(&press("sync"));
        let r = t.run();
        assert!((r.host.0 - 3.0 - CALL).abs() < 1e-9);
        assert!(!t.reached("zero=1"));
    }

    #[test]
    fn utilisation_is_time_not_width() {
        let mut u = Util::new(&fig("prof-util"));
        assert_eq!(u.util(), 50.0);
        assert_eq!(u.capacity(), 50.0);
        assert!(u.reached("half=1") && !u.reached("full=1"));
        u.act(&set("gap", 0.0));
        assert_eq!(u.util(), 100.0);
        assert!(!u.reached("full=1"));
        u.act(&set("sms", 2.0));
        assert_eq!(u.capacity(), 10.0);
        assert!(u.reached("full=1"));
        u.act(&set("kernel", 450.0));
        u.act(&set("gap", 50.0));
        assert_eq!(u.util(), 90.0);
        assert!(u.draw().contains("nvidia-smi utilisation: 90%"));
    }

    #[test]
    fn the_time_lines_and_their_causes() {
        let copy = bars(0);
        assert!((span(&copy) - 3360.0).abs() < 1e-9);
        assert!((busy(&copy, &[Row::Copy]) - 2547.0).abs() < 1e-9);
        let tiny = bars(1);
        assert_eq!(tiny.iter().filter(|b| b.0 == Row::Kernel).count(), 257);
        let loader = bars(2);
        let idle = span(&loader) - busy(&loader, &[Row::Kernel, Row::Copy]);
        assert!((idle - 6030.0).abs() < 1e-9);
        let mut t = Timeline::new(&fig("prof-timeline"));
        assert!(!t.reached("diagnosed=3"));
        for (p, &cause) in CAUSE_OF.iter().enumerate() {
            t.act(&choose("program", p));
            t.act(&choose("cause", 4));
            t.act(&press("check"));
            assert!(!t.done[p]);
            t.act(&choose("cause", cause));
            t.act(&press("check"));
        }
        assert!(t.reached("diagnosed=3"));
        assert!(t.readout().contains("3 of 3"));
        assert!(t.draw().contains("prepare the batch"));
    }

    #[test]
    fn two_runs_find_the_three_faults() {
        let mut m = Method::new(&fig("prof-method"));
        // A name without evidence is wrong.
        m.act(&choose("fault", 1));
        m.act(&press("name"));
        assert_eq!((m.found(), m.wrong), (0, 1));
        m.act(&choose("tool", 1));
        m.act(&press("run"));
        for f in [1, 2] {
            m.act(&choose("fault", f));
            m.act(&press("name"));
        }
        m.act(&choose("tool", 2));
        m.act(&press("run"));
        m.act(&choose("fault", 3));
        m.act(&press("name"));
        assert!(m.reached("found=3&within=1"));
        assert_eq!(m.runs, 2);
        // A fault that is not there never counts.
        m.act(&choose("fault", 5));
        m.act(&press("name"));
        assert_eq!(m.found(), 3);
    }

    #[test]
    fn too_many_runs_miss_the_goal_and_start_again() {
        let mut m = Method::new(&fig("prof-method"));
        for _ in 0..6 {
            m.act(&press("run"));
        }
        assert!(m.over());
        assert!(matches!(
            &m.controls()[1],
            Control::Button { label, .. } if label == "Start again"
        ));
        m.act(&press("run"));
        assert_eq!(m.runs, 0);
        assert!(!m.reached("within=1"));
    }
}
