//! Lesson 5: writing and launching a kernel.
//!
//! Its figures: a one-dimensional launch over an array in memory, with the
//! guard on or off, showing the elements written and missed, the idle
//! threads and where the writes past the end land; a host program of eight
//! lines with a faulty kernel or a refused launch, stepped line by line with
//! and without blocking launches, against the learner's guess of the line
//! that first reports the error; a histogram of 16 elements in two blocks,
//! plain, atomic or private-then-merged; and a tree sum of 16 values in
//! shared memory, level by level, with and without the barrier.
//!
//! The course's CUDA release is 13.2. Sources, all read on 10 December
//! 2026: NVIDIA's CUDA Programming Guide v13.2 from the documentation
//! archive (sections 2.1.1, 2.1.2.1, 2.1.2.2.1, 2.1.3.2, 2.1.4, 2.1.5,
//! 2.1.7 to 2.1.7.3, 2.1.8, 2.1.9.1, 2.5.2, 2.5.3.1, 2.5.3.2, 2.5.4.3,
//! 5.2.3.1, 5.2.5.1, 5.4.1.1, 5.4.4.1, 5.4.5, 5.5.1.4, 5.5.1.5, 5.5.1.8,
//! 5.5.3, 5.5.6); the CUDA C++ Best Practices Guide v13.2 (7.3.2, 7.3.3,
//! 9.1.1, 9.1.2); the CUDA Runtime API v13.2 (error handling:
//! `cudaGetLastError`, `cudaPeekAtLastError`, `cudaGetErrorString`,
//! `cudaGetErrorName`; enum `cudaError`: 1, 9, 700, 719); the CUDA Toolkit
//! 13.2 release notes (Tables 2 and 3, component versions); the CUDA 12.0
//! release notes (1.3, CUDA-MEMCHECK removed); the Installation Guide for
//! Linux v13.2 (section 7, Conda; 4.8.3 and 4.8.4, Ubuntu network
//! repository; Table 3, compilers); NVIDIA's white paper "Floating Point and
//! IEEE 754 Compliance for NVIDIA GPUs" v13.2; the Compute Sanitizer
//! documentation (v2026.4.0); the cuBLAS documentation v13.2; the CCCL
//! repository's README; micromamba's installation page; packages.ubuntu.com
//! (`nvidia-cuda-toolkit`); the READMEs of cudarc (crate 0.19.10 of 24
//! September 2026), Rust-CUDA and rust-gpu; CuPy's "User-Defined Kernels"
//! page (newest release on PyPI 14.2.0); Numba-CUDA's "Writing CUDA Kernels"
//! (numba-cuda 0.30.4 on PyPI); PyTorch 2.15's tutorial "Custom C++ and CUDA
//! Operators".
//!
//! Run for the lesson on laptopone (RTX 3050 Ti Laptop GPU, driver
//! 595.112.07, CUDA 13.2 Update 2, `nvcc -O2 -arch=sm_86`): `saxpy.cu` (also
//! with `-fmad=false` and with n = 0), `devq.cu`, `errors.cu` (three parts,
//! each with and without `CUDA_LAUNCH_BLOCKING=1`), `timing.cu`, `hist.cu`,
//! `reduce.cu` with `thrust::reduce`, `matmul.cu`, and `--resource-usage` on
//! `tile.cu`. The toolkit's install is quoted from the record of the install
//! the course's author made on laptopone the same day. Run on the server:
//! `launch.rs`, the CPU launcher.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![kernel()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "kern-launch" => Box::new(Launch::new(spec)),
        "kern-async" => Box::new(Async::new(spec)),
        "kern-hist" => Box::new(Hist::new(spec)),
        "kern-reduce" => Box::new(Reduce::new(spec)),
        _ => return None,
    })
}

/// The install, as the course's author ran it on laptopone, with the
/// folder renamed `~/cuda`.
const INSTALL: &str = r##"df -h /home                      # the install needs about 4 to 5 GB free while it runs
mkdir -p ~/cuda && cd ~/cuda
curl -Ls https://micro.mamba.pm/api/micromamba/linux-64/latest | tar -xvj bin/micromamba
./bin/micromamba --version       # 2.10.0 on laptopone"##;

/// The file sourced before every use: it changes no profile.
const ENV_SH: &str = r##"# ~/cuda/env.sh: source it in each shell that needs the toolkit; it changes nothing for good
C=$HOME/cuda
export MAMBA_ROOT_PREFIX=$C/mamba-root
export CONDA_PKGS_DIRS=$C/pkgs
export XDG_CACHE_HOME=$C/xdg-cache
export CUDA_ENV=$MAMBA_ROOT_PREFIX/envs/cuda132
export CUDA_HOME=$CUDA_ENV
export PATH=$CUDA_ENV/bin:$C/bin:$PATH"##;

const CREATE: &str = r##". ~/cuda/env.sh
micromamba search -c nvidia --override-channels "cuda-toolkit>=13.2,<13.3"
micromamba create -n cuda132 -c nvidia/label/cuda-13.2.2 -c conda-forge \
  --override-channels --strict-channel-priority -y \
  cuda-nvcc-impl cuda-cudart-dev libcublas-dev nsight-compute
micromamba install -n cuda132 -c nvidia/label/cuda-13.2.2 -c conda-forge \
  --override-channels --strict-channel-priority -y "nsight-systems-cli=2026.3.2.476"
micromamba clean -a -y
nvcc --version"##;

/// What the record of the install shows, and `nvcc --version` as run for
/// this lesson.
const CREATE_RUN: &str = r##"cuda-toolkit 13.2.2 (also 13.2.1, 13.2.0)
Summary: Install: 75 packages, Total download: 915MB ... Transaction finished
Install: 1 packages, Total download: 135MB
Cuda compilation tools, release 13.2, V13.2.86
Build cuda_13.2.r13.2/compiler.37953736_0"##;

/// The lesson's program, run on laptopone.
const SAXPY_CU: &str = r##"// saxpy.cu: y = a*x + y on the GPU, checked against the CPU.
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cuda_runtime.h>

#define CHECK(call) do { cudaError_t e = (call); if (e != cudaSuccess) { \
    std::fprintf(stderr, "%s:%d: %s: %s\n", __FILE__, __LINE__, #call, cudaGetErrorString(e)); \
    std::exit(1); } } while (0)

__host__ __device__ float axpy(float a, float x, float y) { return a * x + y; }

__global__ void saxpy(int n, float a, const float* x, float* y)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) y[i] = axpy(a, x[i], y[i]);
}

// Run SAXPY on n elements; print how many match the CPU exactly and the largest difference.
void run(int n)
{
    size_t bytes = size_t(n) * sizeof(float);
    float* x = (float*)std::malloc(bytes);
    float* y = (float*)std::malloc(bytes);
    float* ref = (float*)std::malloc(bytes);
    for (int i = 0; i < n; ++i) {
        x[i] = std::sin(0.001f * i);
        y[i] = std::cos(0.003f * i);
        ref[i] = axpy(1.1f, x[i], y[i]);           // the CPU's answer
    }
    float *dx, *dy;
    CHECK(cudaMalloc(&dx, bytes));
    CHECK(cudaMalloc(&dy, bytes));
    CHECK(cudaMemcpy(dx, x, bytes, cudaMemcpyHostToDevice));
    CHECK(cudaMemcpy(dy, y, bytes, cudaMemcpyHostToDevice));

    int threads = 256;
    int blocks = (n + threads - 1) / threads;
    saxpy<<<blocks, threads>>>(n, 1.1f, dx, dy);
    CHECK(cudaGetLastError());                       // was the launch accepted?
    CHECK(cudaDeviceSynchronize());                  // did the kernel run to the end?
    CHECK(cudaMemcpy(y, dy, bytes, cudaMemcpyDeviceToHost));

    int same = 0;
    float worst = 0.0f;
    for (int i = 0; i < n; ++i) {
        if (y[i] == ref[i]) ++same;
        worst = std::fmax(worst, std::fabs(y[i] - ref[i]));
    }
    std::printf("n = %8d: %4d blocks, %8d of %8d equal to the CPU, largest difference %.3g\n",
                n, blocks, same, n, worst);
    CHECK(cudaFree(dx)); CHECK(cudaFree(dy));
    std::free(x); std::free(y); std::free(ref);
}

int main(int argc, char** argv)
{
    if (argc > 1) { run(std::atoi(argv[1])); return 0; }
    for (int n : {1, 255, 256, 257, 1000, 1000003}) run(n);
    return 0;
}"##;

const SAXPY_RUN: &str = r##"n =        1:    1 blocks,        1 of        1 equal to the CPU, largest difference 0
n =      255:    1 blocks,      237 of      255 equal to the CPU, largest difference 1.19e-07
n =      256:    1 blocks,      238 of      256 equal to the CPU, largest difference 1.19e-07
n =      257:    2 blocks,      239 of      257 equal to the CPU, largest difference 1.19e-07
n =     1000:    4 blocks,      557 of     1000 equal to the CPU, largest difference 1.19e-07
n =  1000003: 3907 blocks,   603369 of  1000003 equal to the CPU, largest difference 1.19e-07"##;

const SAXPY_ZERO_RUN: &str = "saxpy.cu:40: cudaGetLastError(): invalid argument";

const NOFMA_RUN: &str = r##"n =     1000:    4 blocks,     1000 of     1000 equal to the CPU, largest difference 0
n =  1000003: 3907 blocks,  1000003 of  1000003 equal to the CPU, largest difference 0"##;

/// The devq.cu of "Threads, blocks, grids and the hardware under them".
const DEVQ_RUN: &str = r##"NVIDIA GeForce RTX 3050 Ti Laptop GPU, compute capability 8.6
multiProcessorCount 20
warpSize 32
maxThreadsPerBlock 1024
maxThreadsDim 1024 1024 64
maxGridSize 2147483647 65535 65535
maxThreadsPerMultiProcessor 1536
maxBlocksPerMultiProcessor 16"##;

/// `nvcc --resource-usage` on the tile.cu of "GPU memory".
const RES_RUN: &str = r##"ptxas info    : 0 bytes gmem
ptxas info    : Compiling entry function '_Z11matmulTiledPKfS0_Pfi' for 'sm_86'
ptxas info    : Function properties for _Z11matmulTiledPKfS0_Pfi
    0 bytes stack frame, 0 bytes spill stores, 0 bytes spill loads
ptxas info    : Used 36 registers, used 1 barriers, 2048 bytes smem, 380 bytes cmem[0]
ptxas info    : Compile time = 4.816 ms"##;

/// The error program, run on laptopone.
const ERRORS_CU: &str = r##"// errors.cu: where an error shows up, and what each call reports.
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cuda_runtime.h>

__global__ void fill(float* y, int n, float v)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) y[i] = v;
}

// The bug: an offset of 300 million elements, 1.2 GB past the start of y.
__global__ void wild(float* y, int n)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) y[i + 300000000] = 1.0f;
}

// No guard: 1 024 threads write to an array of n.
__global__ void unguarded(float* y) { y[blockIdx.x * blockDim.x + threadIdx.x] = -1.0f; }

void say(const char* what, cudaError_t e)
{
    std::printf("%-34s %-28s %s\n", what, cudaGetErrorName(e), cudaGetErrorString(e));
}

int main(int argc, char** argv)
{
    const char* part = argc > 1 ? argv[1] : "config";
    const int n = 1000;
    float* d;
    float* e;
    say("cudaMalloc(&d)", cudaMalloc(&d, n * sizeof(float)));
    say("cudaMalloc(&e)", cudaMalloc(&e, n * sizeof(float)));
    float h[n];

    if (std::strcmp(part, "config") == 0) {
        fill<<<4, 2048>>>(d, n, 1.0f);              // more threads a block than allowed
        say("cudaPeekAtLastError()", cudaPeekAtLastError());
        say("cudaGetLastError()", cudaGetLastError());
        say("cudaGetLastError() again", cudaGetLastError());
        fill<<<0, 256>>>(d, n, 1.0f);               // n = 0 gives 0 blocks
        say("after <<<0, 256>>>: cudaGetLastError()", cudaGetLastError());
        fill<<<4, 256>>>(d, n, 2.0f);
        say("good launch: cudaGetLastError()", cudaGetLastError());
        say("cudaMemcpy(h, d)", cudaMemcpy(h, d, sizeof h, cudaMemcpyDeviceToHost));
        std::printf("h[999] = %g\n", h[999]);
    } else if (std::strcmp(part, "wild") == 0) {
        wild<<<4, 256>>>(d, n);
        fill<<<4, 256>>>(d, n, 3.0f);
        say("after two launches: cudaGetLastError()", cudaGetLastError());
        say("cudaMemcpy(h, d)", cudaMemcpy(h, d, sizeof h, cudaMemcpyDeviceToHost));
        say("cudaGetLastError()", cudaGetLastError());
        say("cudaGetLastError() again", cudaGetLastError());
        say("cudaMalloc(&e) again", cudaMalloc(&e, n * sizeof(float)));
    } else if (std::strcmp(part, "overrun") == 0 || std::strcmp(part, "overrun5") == 0) {
        int blocks = part[7] == '5' ? 5 : 4;
        fill<<<4, 256>>>(e, n, 7.0f);               // e holds 7s
        unguarded<<<blocks, 256>>>(d);               // 1 024 or 1 280 writes to an array of 1 000
        say("cudaGetLastError()", cudaGetLastError());
        say("cudaDeviceSynchronize()", cudaDeviceSynchronize());
        say("cudaMemcpy(h, e)", cudaMemcpy(h, e, sizeof h, cudaMemcpyDeviceToHost));
        int changed = 0;
        for (int i = 0; i < n; ++i) changed += h[i] != 7.0f;
        std::printf("d at %p, e at %p (%td bytes apart); elements of e changed: %d\n",
                    (void*)d, (void*)e, (char*)e - (char*)d, changed);
    }
    return 0;
}"##;

const CONFIG_RUN: &str = r##"cudaMalloc(&d)                     cudaSuccess                  no error
cudaMalloc(&e)                     cudaSuccess                  no error
cudaPeekAtLastError()              cudaErrorInvalidValue        invalid argument
cudaGetLastError()                 cudaErrorInvalidValue        invalid argument
cudaGetLastError() again           cudaSuccess                  no error
after <<<0, 256>>>: cudaGetLastError() cudaErrorInvalidValue        invalid argument
good launch: cudaGetLastError()    cudaSuccess                  no error
cudaMemcpy(h, d)                   cudaSuccess                  no error
h[999] = 2"##;

const WILD_RUN: &str = r##"$ ./errors wild
cudaMalloc(&d)                     cudaSuccess                  no error
cudaMalloc(&e)                     cudaSuccess                  no error
after two launches: cudaGetLastError() cudaSuccess                  no error
cudaMemcpy(h, d)                   cudaErrorIllegalAddress      an illegal memory access was encountered
cudaGetLastError()                 cudaErrorIllegalAddress      an illegal memory access was encountered
cudaGetLastError() again           cudaSuccess                  no error
cudaMalloc(&e) again               cudaErrorIllegalAddress      an illegal memory access was encountered
$ CUDA_LAUNCH_BLOCKING=1 ./errors wild
cudaMalloc(&d)                     cudaSuccess                  no error
cudaMalloc(&e)                     cudaSuccess                  no error
after two launches: cudaGetLastError() cudaErrorIllegalAddress      an illegal memory access was encountered
cudaMemcpy(h, d)                   cudaErrorIllegalAddress      an illegal memory access was encountered
cudaGetLastError()                 cudaErrorIllegalAddress      an illegal memory access was encountered
cudaGetLastError() again           cudaSuccess                  no error
cudaMalloc(&e) again               cudaErrorIllegalAddress      an illegal memory access was encountered"##;

const OVERRUN_RUN: &str = r##"$ ./errors overrun
...
cudaGetLastError()                 cudaSuccess                  no error
cudaDeviceSynchronize()            cudaSuccess                  no error
cudaMemcpy(h, e)                   cudaSuccess                  no error
d at 0x7a4e87000000, e at 0x7a4e87001000 (4096 bytes apart); elements of e changed: 0
$ ./errors overrun5
...
cudaGetLastError()                 cudaSuccess                  no error
cudaDeviceSynchronize()            cudaSuccess                  no error
cudaMemcpy(h, e)                   cudaSuccess                  no error
d at 0x73f12b000000, e at 0x73f12b001000 (4096 bytes apart); elements of e changed: 256"##;

const TIMING_CU: &str = r##"// timing.cu: three ways to time one SAXPY on 2^24 elements.
#include <algorithm>
#include <chrono>
#include <cstdio>
#include <vector>
#include <cuda_runtime.h>

__global__ void saxpy(int n, float a, const float* x, float* y)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) y[i] = a * x[i] + y[i];
}

double now_ms()
{
    using namespace std::chrono;
    return duration<double, std::milli>(steady_clock::now().time_since_epoch()).count();
}

double median(std::vector<double> v) { std::sort(v.begin(), v.end()); return v[v.size() / 2]; }

int main()
{
    const int n = 1 << 24, threads = 256, blocks = (n + threads - 1) / threads;
    float *x, *y;
    cudaMalloc(&x, n * sizeof(float));
    cudaMalloc(&y, n * sizeof(float));
    cudaMemset(x, 0, n * sizeof(float));
    cudaMemset(y, 0, n * sizeof(float));
    saxpy<<<blocks, threads>>>(n, 2.0f, x, y);      // a first launch, not timed
    cudaDeviceSynchronize();

    std::vector<double> naive, synced, events;
    cudaEvent_t start, stop;
    cudaEventCreate(&start);
    cudaEventCreate(&stop);
    for (int r = 0; r < 7; ++r) {
        double t0 = now_ms();
        saxpy<<<blocks, threads>>>(n, 2.0f, x, y);
        naive.push_back(now_ms() - t0);              // the launch only
        cudaDeviceSynchronize();

        t0 = now_ms();
        saxpy<<<blocks, threads>>>(n, 2.0f, x, y);
        cudaDeviceSynchronize();
        synced.push_back(now_ms() - t0);

        cudaEventRecord(start);
        saxpy<<<blocks, threads>>>(n, 2.0f, x, y);
        cudaEventRecord(stop);
        cudaEventSynchronize(stop);
        float ms;
        cudaEventElapsedTime(&ms, start, stop);
        events.push_back(ms);
    }
    std::printf("host clock, no sync:   %8.3f ms (min %.3f, max %.3f)\n", median(naive),
                *std::min_element(naive.begin(), naive.end()), *std::max_element(naive.begin(), naive.end()));
    std::printf("host clock, synced:    %8.3f ms (min %.3f, max %.3f)\n", median(synced),
                *std::min_element(synced.begin(), synced.end()), *std::max_element(synced.begin(), synced.end()));
    std::printf("events:                %8.3f ms (min %.3f, max %.3f)\n", median(events),
                *std::min_element(events.begin(), events.end()), *std::max_element(events.begin(), events.end()));
    std::printf("bytes moved a second, by events: %.0f GB/s\n", 12.0 * n / median(events) / 1e6);
    std::printf("%s\n", cudaGetErrorString(cudaGetLastError()));
    return 0;
}"##;

/// One of the six runs; the others are summarised in the text.
const TIMING_RUN: &str = r##"host clock, no sync:      0.003 ms (min 0.003, max 0.004)
host clock, synced:       1.110 ms (min 1.101, max 1.116)
events:                   1.109 ms (min 1.100, max 1.110)
bytes moved a second, by events: 182 GB/s"##;

/// The CPU launcher, as run on the server: its first part.
const LAUNCH_RS: &str = r##"// A CPU "launcher": runs a kernel's body once for every (block, thread), as a launch would.
// It checks a kernel's logic against a plain loop. It says nothing about speed.
#[derive(Clone, Copy)]
struct Idx {
    block: (usize, usize),
    thread: (usize, usize),
    dim: (usize, usize),
}

/// Every block, then every thread in it, in order: one legal schedule of many.
fn launch(grid: (usize, usize), block: (usize, usize), mut body: impl FnMut(Idx)) {
    for by in 0..grid.1 {
        for bx in 0..grid.0 {
            for ty in 0..block.1 {
                for tx in 0..block.0 {
                    body(Idx {
                        block: (bx, by),
                        thread: (tx, ty),
                        dim: block,
                    });
                }
            }
        }
    }
}

fn saxpy(i: Idx, n: usize, a: f32, x: &[f32], y: &mut [f32]) {
    let k = i.block.0 * i.dim.0 + i.thread.0;
    // the guard
    if k < n {
        y[k] = a * x[k] + y[k];
    }
}

// in main: SAXPY at awkward sizes, against a plain loop
for n in [0usize, 1, 255, 256, 257, 1000, 1_000_003] {
    let x: Vec<f32> = (0..n).map(|i| (0.001 * i as f32).sin()).collect();
    let mut y: Vec<f32> = (0..n).map(|i| (0.003 * i as f32).cos()).collect();
    let want: Vec<f32> = x.iter().zip(&y).map(|(a, b)| 1.1 * a + b).collect();
    let blocks = n.div_ceil(256);
    launch((blocks, 1), (256, 1), |i| saxpy(i, n, 1.1, &x, &mut y));
    let same = y.iter().zip(&want).filter(|(a, b)| a == b).count();
    println!("saxpy n = {n:>7}: {blocks:>4} blocks, {same:>7} of {n:>7} equal");
}"##;

const LAUNCH_RUN: &str = r##"saxpy n =       0:    0 blocks,       0 of       0 equal
saxpy n =       1:    1 blocks,       1 of       1 equal
saxpy n =     255:    1 blocks,     255 of     255 equal
saxpy n =     256:    1 blocks,     256 of     256 equal
saxpy n =     257:    2 blocks,     257 of     257 equal
saxpy n =    1000:    4 blocks,    1000 of    1000 equal
saxpy n = 1000003: 3907 blocks, 1000003 of 1000003 equal
saxpy without the guard, n = 1000, 4 blocks of 256: panicked: a slice index past the end"##;

/// The same program's histogram: two blocks on two real threads.
const HIST_RS: &str = r##"for mode in ["plain", "plain", "plain", "atomic", "private"] {
    let start = Barrier::new(2); // both blocks start together
    let h: Vec<AtomicU32> = (0..64).map(|_| AtomicU32::new(0)).collect();
    let global_rmw = AtomicU32::new(0);
    thread::scope(|sc| {
        for half in bins.chunks(n / 2) {
            // block 0 and block 1, one OS thread each
            let (h, global_rmw, start) = (&h, &global_rmw, &start);
            sc.spawn(move || {
                start.wait();
                let mut mine = [0u32; 64]; // a block's shared memory
                for &b in half {
                    match mode {
                        // A load, then a store: another thread's store can fall between.
                        "plain" => {
                            let v = h[b].load(Relaxed);
                            h[b].store(v + 1, Relaxed);
                        }
                        "atomic" => {
                            h[b].fetch_add(1, Relaxed);
                            global_rmw.fetch_add(1, Relaxed);
                        }
                        _ => mine[b] += 1,
                    }
                }
                if mode == "private" {
                    for (b, c) in mine.iter().enumerate() {
                        h[b].fetch_add(*c, Relaxed);
                        global_rmw.fetch_add(1, Relaxed);
                    }
                }
            });
        }
    });
    // ... count, compare with the truth, print
}"##;

const HIST_RS_RUN: &str = r##"histogram   plain: counted 1048576 of 1048576,  0 of 64 bins wrong, atomic adds to the total: 0
histogram   plain: counted 1048576 of 1048576,  0 of 64 bins wrong, atomic adds to the total: 0
histogram   plain: counted 1048576 of 1048576,  0 of 64 bins wrong, atomic adds to the total: 0
histogram  atomic: counted 1048576 of 1048576,  0 of 64 bins wrong, atomic adds to the total: 1048576
histogram private: counted 1048576 of 1048576,  0 of 64 bins wrong, atomic adds to the total: 128"##;

/// The histogram's three kernels, from hist.cu.
const HIST_CU: &str = r##"#define BINS 64

// Plain: a read, an add and a write that other threads can interleave with.
__global__ void histPlain(const int* bin, int n, unsigned* h)
{
    for (int i = blockIdx.x * blockDim.x + threadIdx.x; i < n; i += blockDim.x * gridDim.x)
        h[bin[i]] += 1;
}

// Atomic: each increment is one indivisible read-modify-write in global memory.
__global__ void histAtomic(const int* bin, int n, unsigned* h)
{
    for (int i = blockIdx.x * blockDim.x + threadIdx.x; i < n; i += blockDim.x * gridDim.x)
        atomicAdd(&h[bin[i]], 1u);
}

// Private: each block counts in shared memory, then adds its counts to the total once.
__global__ void histPrivate(const int* bin, int n, unsigned* h)
{
    __shared__ unsigned mine[BINS];
    for (int b = threadIdx.x; b < BINS; b += blockDim.x) mine[b] = 0;
    __syncthreads();
    for (int i = blockIdx.x * blockDim.x + threadIdx.x; i < n; i += blockDim.x * gridDim.x)
        atomicAdd(&mine[bin[i]], 1u);
    __syncthreads();
    for (int b = threadIdx.x; b < BINS; b += blockDim.x) atomicAdd(&h[b], mine[b]);
}"##;

const HIST_RUN: &str = r##"uniform data, n = 1048576, 64 bins, 64 blocks of 256
  plain    counted     9649 of 1048576, 64 of 64 bins wrong, bin 0:     151 (truth 16445)
  atomic   counted  1048576 of 1048576,  0 of 64 bins wrong, bin 0:   16445 (truth 16445)
  private  counted  1048576 of 1048576,  0 of 64 bins wrong, bin 0:   16445 (truth 16445)
skewed data, n = 1048576, 64 bins, 64 blocks of 256
  plain    counted     6427 of 1048576, 64 of 64 bins wrong, bin 0:     114 (truth 790545)
  atomic   counted  1048576 of 1048576,  0 of 64 bins wrong, bin 0:  790545 (truth 790545)
  private  counted  1048576 of 1048576,  0 of 64 bins wrong, bin 0:  790545 (truth 790545)
no error"##;

/// The plain matrix product, one thread an element, from matmul.cu.
const MATMUL_CU: &str = r##"__global__ void matmul(const float* A, const float* B, float* C, int n)
{
    int row = blockIdx.y * blockDim.y + threadIdx.y;
    int col = blockIdx.x * blockDim.x + threadIdx.x;
    if (row < n && col < n) {
        float sum = 0.0f;
        for (int k = 0; k < n; ++k) sum += A[row * n + k] * B[k * n + col];
        C[row * n + col] = sum;
    }
}

// on the host
dim3 block(16, 16);
dim3 grid((n + 15) / 16, (n + 15) / 16);
matmul<<<grid, block>>>(dA, dB, dC, n);"##;

const MATMUL_RUN: &str = r##"plain  n = 512: largest |C - ref| / (|ref| + 1) = 9.06e-07
tiled  n = 512: largest |C - ref| / (|ref| + 1) = 9.06e-07
no error"##;

const GRID2D_RUN: &str = r##"matmul n = 64: one thread an element 4096 of 4096 equal, tiled 4096 of 4096 equal
box sum 37 x 23: 851 of 851 pixels equal, 685 threads idle"##;

/// The block sum of reduce.cu.
const REDUCE_CU: &str = r##"#define THREADS 256

template <bool BARRIER>
__global__ void blockSum(const int* x, int n, int* partial)
{
    __shared__ int s[THREADS];
    int t = threadIdx.x;
    int i = blockIdx.x * THREADS + t;
    s[t] = i < n ? x[i] : 0;                         // 0 for threads past the end
    __syncthreads();
    for (int stride = THREADS / 2; stride > 0; stride /= 2) {
        if (t < stride) s[t] += s[t + stride];
        if (BARRIER) __syncthreads();                // every level waits for the one before
    }
    if (t == 0) partial[blockIdx.x] = s[0];
}

// on the host: one partial sum a block, added up on the CPU; then the library's answer
blockSum<true><<<blocks, THREADS>>>(dx, n, dp);
int t = thrust::reduce(thrust::device, dx, dx + n, 0);"##;

const REDUCE_RUN: &str = r##"with    barrier, run 0: sum 6000000 (truth 6000000), 0 of 3907 blocks wrong
with    barrier, run 1: sum 6000000 (truth 6000000), 0 of 3907 blocks wrong
with    barrier, run 2: sum 6000000 (truth 6000000), 0 of 3907 blocks wrong
without barrier, run 0: sum 1329843 (truth 6000000), 3907 of 3907 blocks wrong
without barrier, run 1: sum 1329477 (truth 6000000), 3907 of 3907 blocks wrong
without barrier, run 2: sum 1333092 (truth 6000000), 3907 of 3907 blocks wrong
thrust::reduce: 6000000
no error"##;

const TREE_RUN: &str = "tree sum of 512 values: 3052 in 9 levels (truth 3052); without barriers, one schedule gives 56";

/// The tolerance question: f32 values summed in two orders.
const TOL_N: f64 = 4096.0;
/// The atomics question: elements, bins and blocks.
const AT_N: u64 = 1 << 20;
const AT_BINS: u64 = 64;
const AT_BLOCKS: u64 = 64;
/// The two-dimensional question: n, block side, blockIdx and threadIdx.
const MM: (u64, u64, (u64, u64), (u64, u64)) = (100, 16, (3, 2), (5, 7));

#[allow(clippy::too_many_lines)]
fn kernel() -> Lesson {
    let u = 2f64.powi(-24);
    let tol = ((TOL_N - 1.0) + TOL_N.log2()) * u;
    let (mn, side, (bx, by), (tx, ty)) = MM;
    let (row, col) = (by * side + ty, bx * side + tx);
    let hist = Hist::new(&fig("kern-hist").set("mode", 2));
    let reduce = Reduce::new(&fig("kern-reduce").set("barrier", 0));
    let wrong_sum = reduce.finished_sum();
    Lesson::new("gpus", "kernel", "Writing and launching a kernel", 30)
    .summary("Install the CUDA Toolkit without root, write a kernel with its host program, compile and launch it, find where an error appears and why it appears late, check the result against the CPU with a tolerance, repair a histogram's race three ways, and sum in a tree with the barriers in the right place.")
    .text(
        r#"
**From reading kernels to running them.** Four lessons have shown CUDA without compiling any of it. *Threads, blocks, grids and the hardware under them* left you `vecAdd` and `devq.cu`; *GPU memory: global, shared, registers* left `matmulTiled` and a `--resource-usage` line; *Host and device: transfers and pinned memory* left `xfer.cu`. Each said: once the toolkit is installed. This lesson installs it, then writes a whole program, launches it, and does the two things nobody tells you about until they bite: finding out that something went wrong, and finding out that the answer is right.

**The toolkit, and the one route this course took.** The driver is already on laptopone (the first lesson read it). What is missing is the **CUDA Toolkit**: the compiler `nvcc`, the runtime library and its headers, and the libraries. Its release notes (13.2, Table 3, *CUDA Toolkit and Corresponding Driver Versions*) set the driver it needs: CUDA 13.2 GA requires ">=595.45.04" on Linux; laptopone's 595.112.07 is the same branch and newer.

The course was written with a toolkit installed **without root**: CUDA 13.2 Update 2 from NVIDIA's own conda channel, with **micromamba** (a single static program that makes conda environments), into a folder in the home directory. Three reasons. It needs no administrator rights. Nothing system-wide changes: no package of the distribution, no file under `/etc` or `/usr`, no shell profile. And the driver is not touched: the driver is the one part that must be installed system-wide, and it is there already. NVIDIA's Installation Guide for Linux v13.2 (section 7, *Conda Installation*) names the route: "The Conda packages are available at https://anaconda.org/nvidia", a release is pinned by its label ("`conda install cuda -c nvidia/label/cuda-12.4.0`" is its example), and "Install CUDA in a dedicated Conda environment instead of the base environment". Its section 7.5 adds: "If you need to reduce your installation further, replace `cuda-libraries-dev` with the specific libraries you need." micromamba's installation page gives the one line that fetches it, and says that "all environments and cache will be created by default under the `MAMBA_ROOT_PREFIX` environment variable": so a folder holds everything.

Two other routes, named and not taken here. Ubuntu's own package, `sudo apt install nvidia-cuda-toolkit`, which on Ubuntu 26.04 (resolute) is version 12.4.131 (packages.ubuntu.com): an older release than the course's 13.2, so some of what later lessons cite would not match. And NVIDIA's apt repository, by the guide's sections 4.8.3 and 4.8.4: install the `cuda-keyring` package for your release, `apt update`, then `apt install cuda-toolkit`, as root. Both change the system; neither was run for this course.
"#,
    )
    .task(&format!(
        r#"
Install the toolkit on laptopone this way. These are the commands of the install the course's author ran there on 10 December 2026, in a folder renamed `~/cuda`; the comments and the output below are from that record. First micromamba:

```bash
{INSTALL}
```

Then save this as `~/cuda/env.sh`. It is sourced, never added to a profile, so nothing stays changed after the shell closes:

```bash
{ENV_SH}
```

Then the environment: `nvcc` and the runtime, cuBLAS, and the two profilers of *Profiling a GPU program* (Nsight Compute here; the Nsight Systems command line from conda-forge, as the nvidia channel has none for 13.2):

```bash
{CREATE}
```

```
{CREATE_RUN}
```

On weak Wi-Fi the download of 915 MB took about 30 minutes; the environment was 2.4 GB on disk before the Nsight Systems CLI; after it and the clean-up, `~/cuda` is 3.9 GB. Three things the record found. `-c nvidia/label/cuda-13.2.2` alone fails: the packages need conda-forge for `libgcc` and `libstdcxx`. `cuda-nvcc-impl` is `nvcc` without a compiler of its own, so it uses the system's `g++` 15.2, inside the "6.x - 15.x" the Installation Guide's Table 3 allows for 13.2; the plain `cuda-nvcc` package would pull in a conda `gcc`. And the metapackage `cuda-toolkit` would bring everything, the debugger and Compute Sanitizer included, which this slim set leaves out. To remove it all: `rm -rf ~/cuda`.

On laptoptwo the MX150 is compute capability 6.1, which CUDA 13 does not compile for (the first lesson); laptopthree and the Mac have no Nvidia GPU.
"#
    ))
    .choice(
        "route",
        "A friend's laptop has the same RTX 3050 Ti as laptopone, but `nvidia-smi` shows driver 580.95 and \"CUDA Version: 13.0\". He follows this route, label `cuda-13.2.2`, and builds `saxpy.cu` with `-arch=sm_86`. What should he expect?",
        &[
            "The install refuses: micromamba checks that the driver is 595 or newer",
            "It installs, and the program runs: a 13.x program runs on a driver of 580 or later by minor version compatibility, with a limited feature set, and `sm_86` code needs no compiling by the driver",
            "The install replaces his driver with a 595 one from the conda channel",
            "nvcc refuses to compile, because the toolkit is newer than the driver",
        ],
        1,
        "It runs. The conda environment never touches the driver: nothing in it is a kernel module, which is the point of the route. The release notes' Table 2 gives \">= 580\" as the minimum driver for the 13.x series under **minor version compatibility**, which *Why a GPU: throughput against latency* met as \"with limited feature-set\". Compiling needs no driver at all: `nvcc` is a compiler, and it would run on a machine without a GPU.\n\nWhat could fail is PTX that the driver must compile when the program loads: PTX written by a 13.2 compiler needs a driver as new as 13.2. With `-arch=sm_86` the fatbinary holds a cubin for his GPU, so the driver loads it as it is. The cleaner choice is still the label that matches his driver's branch, such as a 13.0 one, so that nothing rests on the compatibility rules.",
    )
    .hint("Ask what part of this route touches the driver, and what the release notes say about 13.x programs on a 580 driver.")
    .text(&format!(
        r#"
**SAXPY, the whole program.** The Programming Guide v13.2 builds its first complete program, `vecAdd` with explicit memory management (sections 2.1.3.2 and 2.1.5), in eleven steps: allocate on the host; fill the inputs; `cudaMalloc` on the device; `cudaMemcpy` the inputs over; work out the grid with `cuda::ceil_div`; launch; `cudaDeviceSynchronize`; copy the result back; compute the same thing on the CPU; compare within a tolerance (its `vectorApproximatelyEqual`, epsilon 0.00001); free both sides. Here is the same program for this course's first kernel, SAXPY (y = a·x + y), with every call checked. It was compiled and run on laptopone:

```cpp
{SAXPY_CU}
```

Line by line, what is new:

- `__global__` "is used to indicate the entry point for a kernel" (guide 2.1.8): it runs on the device, is launched from the host, and "Kernels are functions with a `void` return type" (2.1.2.1). Its results go into memory you pass it, here `y`.
- `__device__` marks a function that is compiled for the GPU and called from other device code (2.1.8). `axpy` is marked `__host__ __device__`, which instructs the compiler "to generate both a GPU and a CPU code" (2.1.9.1): one source for the kernel and for the CPU's reference. (Hold that thought: the same source is not the same arithmetic.)
- The index and the guard are those of *Threads, blocks, grids and the hardware under them*: one thread an element, ⌈n ÷ 256⌉ blocks, and `if (i < n)` for the threads past the end.
- `saxpy<<<blocks, threads>>>(...)` launches it. "Kernel launches are asynchronous with respect to the host thread" (2.1.2.2.1): the line returns before any thread has run, and it returns nothing.
- `cudaDeviceSynchronize` "blocks the host thread until all previously issued work on the GPU has completed" (2.1.4). The guide's own example puts it there; here the `cudaMemcpy` after it would wait anyway (the last lesson), and the call is there for its error, below.
- `CHECK` wraps every call that returns a `cudaError_t`. The guide's own macro (2.1.7) prints and goes on; this one stops the program, so that nothing runs on after a failure.
"#
    ))
    .text(&format!(
        r#"
**What `nvcc` does with it.** A `.cu` file holds code for two processors. The guide's section 2.5.2: `nvcc` "separates the device code from the host code" and sends each to its compiler. The host part goes to the system's C++ compiler (`g++` here), with each `<<<...>>>` replaced by calls into the runtime. The device part becomes **PTX**, NVIDIA's virtual instruction set, and `ptxas` turns PTX into a **cubin** for a real GPU, whose instruction set "is identified by its SM version". Both are packed into a **fatbin** inside the program, which "can embed multiple PTX and Cubin targets". Without `-arch`, `nvcc` targets "the earliest GPU architecture" the toolkit supports (2.5.3.1), which `nvcc --dryrun` showed to be `sm_75` for 13.2 on laptopone; `-arch=sm_86` gives "PTX and Cubin" for laptopone's GPU. By default the runtime is linked statically (2.5.3.2), so the program needs no library path to run.

On laptopone, CUDA 13.2 Update 2, RTX 3050 Ti Laptop GPU:

```bash
nvcc -O2 -arch=sm_86 -o saxpy saxpy.cu
./saxpy
```

```
{SAXPY_RUN}
```

Every size passed its check, the awkward ones too: one element, one short of a block, one over. Not every element is *equal* to the CPU's, and the difference is never above 1.19 × 10⁻⁷, which is 2⁻²³, one unit in the last place of a number between 1 and 2. A later step says why. And n = 0:

```
$ ./saxpy 0
{SAXPY_ZERO_RUN}
```

⌈0 ÷ 256⌉ = 0 blocks, and a grid of 0 blocks is not a launch: the runtime refuses it. An empty input is a case your host code must handle before the launch.

The two programs the earlier lessons left you ran here too. `devq.cu`, built as that lesson says (`nvcc -O2 -o devq devq.cu`, for the default target):

```
{DEVQ_RUN}
```

Each limit is the compute capability 8.6 of the guide's Table 30, and laptopone has 20 SMs. And `nvcc -arch=sm_86 --resource-usage -c tile.cu` on the `matmulTiled` of *GPU memory: global, shared, registers*:

```
{RES_RUN}
```

36 registers a thread, 2 048 bytes of shared memory a block (the two 16 × 16 tiles of floats, as that lesson worked out), no spills; `-Xptxas -warn-spills` printed nothing.
"#
    ))
    .figure(
        fig("kern-launch"),
        "A one-dimensional launch over an array `y` of n floats. Set n, the block size and the number of blocks, and turn the guard `if (i < n)` on or off. The top row is memory as the model lays it out: `y`, the rest of its allocation, a second array `z` and then addresses that belong to nothing. The model rounds each allocation up to 1 024 floats (4 KiB) and puts `z` directly after `y`, because laptopone's two `cudaMalloc` calls of 4 000 bytes landed 4 096 bytes apart in the lesson's run; a real allocator promises neither. The middle row is what the threads wrote, the bottom row the threads themselves. A grid of 0 blocks is refused, as on laptopone.",
    )
    .goal(
        "right",
        "Make a launch that is right for n = 1 000: every element written, nothing written outside `y`, with as few blocks as your block size allows.",
        fig("kern-launch").set("grid", 1),
        "n=1000&right=1&fewest=1",
        "⌈1 000 ÷ block⌉ blocks with the guard on: 4 blocks of 256, 8 of 128, 2 of 512, 1 of 1 024, 16 of 64 or 32 of 32. Every one launches 1 024 threads, and the guard sends the last 24 home.\n\nNow turn the guard off and keep 4 blocks of 256: the 24 extra threads write past `y` into the rest of its allocation, and nothing reports it. One more block writes 256 more floats, and those land in `z`. Both were run on laptopone (`./errors overrun` and `./errors overrun5`, below): no error at any call, and in the second, 256 elements of the other array changed. In Rust on the CPU the same bug stops the program at the slice; in C on the CPU it is as silent as here; on the GPU it stops only when an address belongs to nothing.",
    )
    .hint("Choose the block size first, then divide 1 000 by it and round up. Keep the guard on.")
    .text(&format!(
        r#"
**When something goes wrong.** The guide's section 2.1.7: "Every CUDA API returns a value of an enumerated type, `cudaError_t`", and "In production applications, it is best practice to always check and manage the return value of every CUDA API call." A launch is not a call that returns a value. The runtime keeps an **error state** for each host thread (2.1.7.1): "`cudaGetLastError` returns current error state and then resets it to `cudaSuccess`", and `cudaPeekAtLastError` (the guide's 2.1.7.1 and 2.1.7.2 spell it `cudaPeekLastError`; the Runtime API's name, and the guide's own Note, have the "At") returns it "without resetting it". So after a launch you ask the state.

What the answer means is narrow: "A value of `cudaSuccess` when checking the error state immediately after a kernel launch does not mean the kernel has executed successfully or even started execution." It means the launch was accepted. An error *during* the kernel comes later (2.1.7.2): "CUDA kernel launches and many runtime APIs are asynchronous", and "error code from an asynchronous error, such as an invalid memory access by a kernel, will be returned by every CUDA runtime API until the error state has been cleared by calling `cudaGetLastError`."

The program `errors.cu` (in the task below) has two bugs to show both kinds. First a launch of 2 048 threads a block, past the limit of 1 024, and then a grid of 0 blocks; on laptopone, the first column is what was asked, the second and third the name and text of what came back:

```
{CONFIG_RUN}
```

A refused launch is reported at once, as `cudaErrorInvalidValue` ("invalid argument", as in the guide's own example of 2.1.7.3), and once read it is gone. (The Runtime API's description of error 9, `cudaErrorInvalidConfiguration`, still names "too many threads or blocks"; the 13.2 runtime on laptopone, like the guide's example, returned 1.) Second, a kernel that writes 1.2 GB past its array, then a good kernel, then the calls the guide names, without and with `CUDA_LAUNCH_BLOCKING=1`:

```
{WILD_RUN}
```

Without it, the check right after the two launches said success: the faulty kernel had not run yet. The error arrived at the next call that waited for the GPU, the copy, a line later and in a different place in your code. With the variable set, "Synchronous execution is useful for debugging purposes" (guide 5.2.3.1): each launch waits for its kernel, and the error is reported at the check after the launches. The Runtime API's entry for error 700, `cudaErrorIllegalAddress`, explains the rest: "This leaves the process in an inconsistent state", any further CUDA work returns the same error, and "To continue using CUDA, the process must be terminated and relaunched."
"#
    ))
    .figure(
        fig("kern-async"),
        "The host side of `errors.cu` as eight lines, and under it the GPU, on a time line in ticks: the model's unit, in which a host call takes 1 tick and a kernel 3. Pick the bug (a kernel that faults, or a launch with too many threads), set CUDA_LAUNCH_BLOCKING, and pick the line you think first returns an error. Then press Step: each line shows what it returned. The rules are the guide's and the Runtime API's, as laptopone's runs showed them: a launch returns at once unless launches block; a copy back waits for the kernels before it; a refused launch sets the error state; a fault is noticed by the first call after it happened, and from then on every call but the second `cudaGetLastError` reports it. Changing the bug, the switch or your guess starts the program again.",
    )
    .goal(
        "surface",
        "With the faulty kernel and without CUDA_LAUNCH_BLOCKING, pick the line that first returns an error, then step the program to its end.",
        fig("kern-async"),
        "bug=fault&blocking=0&right=1",
        "Line 4, the copy back. The faulty kernel is launched at line 1 and runs on the GPU while the host goes on; the check at line 3 asks before the fault has happened and gets `cudaSuccess`. `cudaMemcpy` waits for the kernels queued before it, the fault happens while it waits, and it returns `cudaErrorIllegalAddress`.\n\nThe tempting answer, line 3, is right only with `CUDA_LAUNCH_BLOCKING=1`: then the launch at line 1 waits for its kernel, and the check two lines on sees the error. Try it, and try the refused launch, which surfaces at line 3 either way, because the runtime refuses it before anything runs. On laptopone it went exactly so.",
    )
    .hint("Ask, for each line, whether the faulty kernel has finished by then. Which call is the first that waits for the GPU?")
    .choice(
        "sticky",
        "After the faulty kernel, `cudaGetLastError()` has returned `cudaErrorIllegalAddress`, and a second `cudaGetLastError()` returned `cudaSuccess`. What does a `cudaMalloc` after that return?",
        &[
            "`cudaSuccess`: the error state was reset, so the program can go on",
            "`cudaErrorIllegalAddress` again: the process is in an inconsistent state, and only a new process can use CUDA",
            "`cudaErrorMemoryAllocation`: the faulty kernel used up the device's memory",
            "Nothing: it waits for ever for the faulty kernel",
        ],
        1,
        "The error again. `cudaGetLastError` resets the per-thread error state, which is why the second call said success; it does not repair the context. The Runtime API on error 700: \"This leaves the process in an inconsistent state\", further CUDA work returns the same error, and \"To continue using CUDA, the process must be terminated and relaunched.\" On laptopone, `cudaMalloc(&e) again` returned it, after the error state had read success.\n\nA refused launch is different: `cudaErrorInvalidValue` was read once and gone, and the next launch and copy worked. So a program can recover from a bad launch configuration, and not from a fault inside a kernel. A PyTorch process that has hit \"an illegal memory access\" is in the same state: restart it.",
    )
    .text(&format!(
        r#"
**Timing a kernel.** Because a launch returns before the kernel runs, a clock read around the launch line times the launch, not the work. The Best Practices Guide v13.2 (9.1.1): use `cudaDeviceSynchronize()` "immediately before starting and stopping the CPU timer"; or time on the GPU with events (9.1.2), where `cudaEventElapsedTime()` "returns the time elapsed between the recording of the `start` and `stop` events", in milliseconds. `timing.cu` (in the task) does all three on SAXPY over 2²⁴ floats; on laptopone, on mains power, with nothing else on the GPU and no compile running, one of six runs:

```
{TIMING_RUN}
```

The six runs' medians: no sync 0.003 ms in all six; synced 1.104 to 1.126 ms; events 1.101 to 1.111 ms. So about 1.1 ms, and the clock without a sync is wrong by a factor of about 370. Two times that agree, by two methods, are what you can trust. The bytes a second, 12 × 2²⁴ ÷ 1.109 ms ≈ 182 GB/s, is the kernel's own measure of laptopone's memory, which *Why a GPU: throughput against latency* said you would measure rather than take from memory; *Profiling a GPU program* will compare it with what the profiler reads.

**Checking a kernel.** A kernel that runs without an error may still be wrong. The guide's program does the only thing that tells you: compute the answer on the CPU, compare, at sizes that catch the edges (0, 1, one short of a block, one over, a large one that is not a power of two). Two traps in the comparison.

First, `==` is the wrong test for floats. 603 369 of 1 000 003 elements equalled the CPU's; built with `-fmad=false`, every one did:

```
{NOFMA_RUN}
```

The guide (5.5.6): with `-fmad=true`, the default (nvcc's documentation), the compiler "enables contraction of floating-point multiplies and adds/subtracts into floating-point multiply-add operations", so `a * x + y` becomes one fused multiply-add with one rounding, where the CPU's build (x86-64 baseline, as in *Floating-point error and when it grows*) rounds twice. NVIDIA's white paper *Floating Point and IEEE 754 Compliance for NVIDIA GPUs* (v13.2, 5.4): "Differences are not automatically evidence that the result computed by the GPU is wrong." The fused result is the more accurate one. And order: "(A+B)+C is not guaranteed to equal A+(B+C)" (Best Practices 7.3.2), so a parallel sum, which adds in another order than a loop, differs too. Compare with a tolerance, as that lesson taught, and keep `-fmad=false` as a tool for finding out whether a difference is contraction.

Second, a write out of bounds does not fail as a Rust slice does on the CPU. On laptopone, an unguarded kernel wrote 24 floats past an array of 1 000, and then 280:

```
{OVERRUN_RUN}
```

No call reported anything. The first overrun landed in unused bytes of `y`'s allocation; the second overwrote 256 elements of another array. Only an address that is not mapped at all faults (the 1.2 GB of `wild`); an address between allocations may not. The tool that finds these is **Compute Sanitizer**: "The memcheck tool is capable of precisely detecting and attributing out of bounds and misaligned memory access errors" (its documentation, v2026.4.0), run as `compute-sanitizer --tool memcheck ./errors overrun5`, with line numbers if you compile with `-lineinfo`. It replaced CUDA-MEMCHECK, which "is removed from CUDA 12.0" (12.0 release notes); 13.2 ships it (release notes, component table), but the slim install above leaves it out, so it was not run for this lesson. It is a package of NVIDIA's channel: find its name with `micromamba search -c nvidia/label/cuda-13.2.2 --override-channels "*sanitizer*"` before you add it to the environment.
"#
    ))
    .about(
        "tol",
        "A GPU sums 4 096 positive `f32` values by a tree, and you check it against a plain loop on the CPU. With the bounds of *Floating-point error and when it grows*, (n − 1)·u for the loop and log₂ n · u for the tree, u = 2⁻²⁴, how large a relative difference between the two must your test allow? Give it in units of 10⁻⁴.",
        (tol * 1e4 * 100.0).round() / 100.0,
        0.05,
        "× 10⁻⁴",
        &format!(
            "Each result may be off the true sum by its own bound, in opposite directions, so the test allows their sum: (4 095 + 12) × 2⁻²⁴ = 4 107 ÷ 16 777 216 ≈ {} × 10⁻⁴. For positive values the error relative to the sum of the absolute values is the error relative to the sum.\n\nThat is the worst case; real differences are far smaller (the matrix product below differs by under 10⁻⁶). A tolerance of 10⁻⁵ chosen by habit would be too tight for a worst case of this size, and one of 10⁻² would hide a real bug. Notice, though, that one lost element of 4 096 alike values (2.44 × 10⁻⁴ of the sum) sits just under this worst case: a bound guarantees no false alarms, not that it catches every bug. To catch a lost element, test with data whose sum is exact (small integers in `f32`) as well as with a tolerance.",
            tidy(tol * 1e4, 2)
        ),
    )
    .hint("Add the two bounds: 4 095 roundings for the loop, log₂ 4 096 = 12 for the tree, each worth 2⁻²⁴.")
    .text(&format!(
        r#"
**A kernel's logic, on the CPU.** A launch is a loop over blocks and threads that calls the kernel's body with its indices, and nothing stops you from writing that loop yourself. This Rust program, `launch.rs`, does, and checks each kernel of this lesson against a plain loop. It runs the blocks in order, which is one of the schedules a GPU may choose; so it checks the arithmetic and the indices, and says nothing about speed or about races. Its first part, built with `rustc -O` (1.99.1) on the server:

```rust
{LAUNCH_RS}
```

```
{LAUNCH_RUN}
```

Here every element is equal: both sides are Rust on the same CPU, without a fused multiply-add. The unguarded kernel stops at once: a slice knows its length. That is the safety the GPU does not give you, and the reason the check belongs in every kernel's tests.

**A race in a kernel: the histogram.** Count how many elements fall in each of 64 bins, one thread an element: `h[bin[i]] += 1`. Two threads with the same bin each read the count, add one, and write it back, and when their reads come before either write, one increment is lost: the lost update of *Races, and why they are hard to see*, now with thousands of threads. Three repairs, all in `hist.cu`:

```cpp
{HIST_CU}
```

`atomicAdd` makes the read, the add and the write one operation: "Atomic functions perform read-modify-write operations on shared data, making them appear to execute in a single step", on global or shared memory, returning the old value (guide 5.4.5). The private histogram counts in each block's shared memory, then adds each block's 64 counts to the total once. The third repair is to sort the data by bin first, so that each bin's elements are a run you can count without collisions; it is the one to choose when the data is sorted anyway.

On laptopone, 2²⁰ elements in 64 blocks of 256 threads:

```
{HIST_RUN}
```

The plain kernel counted under 1% of the elements, and differently each run (9 649 here, 9 338 the next). One explanation fits, though nothing here measured it: thousands of threads in many warps across the 20 SMs read the same 64 counts at once, and each write puts back a count that others had already read, so nearly every increment is overwritten. (Collisions inside one warp alone would lose only about a fifth.) The atomic and private versions are right on both data sets. On the skewed data three in four elements go to bin 0, so with plain atomics most increments queue on one word; the private version sends 64 × 64 = 4 096 atomic adds to global memory instead of 1 048 576.

The same race on the CPU, in the second part of `launch.rs`: two blocks, each on its own OS thread, the plain case as an atomic load and then an atomic store (two operations, so no undefined behaviour in Rust, and a real gap for the other thread):

```rust
{HIST_RS}
```

```
{HIST_RS_RUN}
```

Right in all three plain runs. In four more runs of the same program, one of the twelve plain histograms lost 423 counts, all in one bin. Two threads on a shared CPU rarely meet in the gap; thousands on a GPU always do. A race that a CPU test passes is still a race.
"#
    ))
    .figure(
        fig("kern-hist"),
        "A model of 16 elements counted into 4 bins by two blocks of 8 threads. Press an element to change its bin, or pick a data set. Pick the kernel: plain, atomic, or private counts in shared memory merged at the end. The model's timing: the 8 threads of a block run as one warp, so for the plain kernel they all read their bins' counts, then all write them plus one, and a bin hit by several of them gains one; with the blocks overlapping, both blocks read before either writes. The bars are the counts against the truth (the outline). Under them, the atomic additions to global memory, and the longest queue of them on one address: a model of contention, not of time.",
    )
    .goal(
        "lost",
        "Make the plain kernel lose 15 of the 16 increments.",
        fig("kern-hist"),
        "mode=plain&lost=15",
        "All 16 elements in one bin, with the blocks overlapping. Every thread of both blocks reads the count 0, every thread writes 1, and the bin ends at 1: 15 lost. Without the overlap, block 1 reads block 0's result and the bin ends at 2.\n\nThat is laptopone's run in small: the skewed data lost more in bin 0 than anywhere, 114 counted of 790 545, because the more threads share a bin, the more of them read the same old value. Spread data loses least, but it still loses: even 4 bins spread evenly over a block of 8 put two threads on every bin. Atomic and private give 16 in every case.",
    )
    .hint("Lost updates need threads that read the same count before any of them writes. Put as many threads as you can on one bin.")
    .number(
        "atomics",
        &format!(
            "`histPrivate` runs on {} elements with {} bins in {} blocks. How many atomic additions reach global memory?",
            grouped(u128::from(AT_N)),
            AT_BINS,
            AT_BLOCKS
        ),
        (AT_BINS * AT_BLOCKS) as f64,
        "atomic adds",
        &format!(
            "{} × {} = {}: each block adds each of its {} counts once, whatever the data. `histAtomic` makes {} of them, one an element: {} times as many, and on skewed data most of them queue on one address. The private version's other {} atomic adds go to shared memory, on the SM.\n\nIn the figure: {} global atomic adds for the plain atomic kernel, {} with private counts (2 blocks × 4 bins). The count does not depend on n: only on blocks and bins. That is why the kernel uses few blocks that loop over the data, not one block for every 256 elements.",
            AT_BLOCKS,
            AT_BINS,
            grouped(u128::from(AT_BINS * AT_BLOCKS)),
            AT_BINS,
            grouped(u128::from(AT_N)),
            AT_N / (AT_BINS * AT_BLOCKS),
            grouped(u128::from(AT_N)),
            Hist::new(&fig("kern-hist")).global_atomics(),
            hist.global_atomics(),
        ),
    )
    .hint("Count the merge: how many counts does each block hold, and how many blocks add theirs?")
    .text(&format!(
        r#"
**Two dimensions: the product and the convolution.** A matrix product with one thread for each element of C is the guide's two-dimensional index (*Threads, blocks, grids and the hardware under them*) with a loop inside. From `matmul.cu`:

```cpp
{MATMUL_CU}
```

Each thread reads a row of A and a column of B from global memory; *GPU memory: global, shared, registers* counted what that costs and wrote `matmulTiled` to read each element once into a tile. Both kernels ran on laptopone for n = 512, against a CPU product summed in `double`:

```
{MATMUL_RUN}
```

The same largest difference for both: the tiled kernel adds the same products in the same order, only from shared memory. A two-dimensional **convolution** is the same pattern with a small window: each output pixel is a weighted sum of its neighbourhood. The heat stencil of *Domain decomposition and halo exchange* is one, with a fixed kernel of weights. Its new question is the border: a thread at the edge of the image has neighbours outside it, and the kernel must decide what they are (0 here, the nearest pixel elsewhere) with a test for each side, beside the guard. The last part of `launch.rs` checks the product and a 3 × 3 box sum over a 37 × 23 image with zeros outside:

```
{GRID2D_RUN}
```

37 × 23 = 851 pixels in 3 × 2 blocks of 16 × 16: 1 536 threads, 685 of them idle. All equal.
"#
    ))
    .number(
        "elem2d",
        &format!(
            "`matmul` on {mn} × {mn} matrices with 16 × 16 blocks. Thread ({tx}, {ty}) of block ({bx}, {by}), as (x, y), computes one element of C. Which, as the index `row * n + col`?"
        ),
        (row * mn + col) as f64,
        "",
        &format!(
            "row = blockIdx.y × 16 + threadIdx.y = {by} × 16 + {ty} = {row}; col = blockIdx.x × 16 + threadIdx.x = {bx} × 16 + {tx} = {col}; index {row} × {mn} + {col} = {}. It reads row {row} of A and column {col} of B.\n\nThe usual slip is to pair x with the row. In the guide's convention x moves fastest and is the column, so neighbouring threads of a warp have neighbouring `col` and write neighbouring elements of C: the order that *Coalescing, occupancy and other reasons a kernel is slow* will show is the fast one.",
            row * mn + col
        ),
    )
    .hint("x goes with the column, y with the row; each is the block's index times 16 plus the thread's.")
    .text(&format!(
        r#"
**A reduction: the kernel that is not embarrassingly parallel.** A sum has one output and n inputs, so the threads must combine their work. Within a block, the usual way is a **tree** in shared memory: each thread loads one value; then in each level the first half of the active threads add the value one stride away, and the stride halves, 128, 64, …, 1 for a block of 256, until `s[0]` holds the block's sum. Between levels there must be a barrier, `__syncthreads()`: a level reads what the level before wrote, and other warps wrote it. Across blocks there is no barrier (blocks may run in any order), so each block writes its partial sum and a second step adds those: a second, smaller launch, or one `atomicAdd` a block, or the CPU. From `reduce.cu`:

```cpp
{REDUCE_CU}
```

The barrier inside the loop is reached by every thread of the block, also those with nothing to add, which is the rule of the guide's 5.4.4.1: `__syncthreads()` is "permitted in conditional code, but only if the condition evaluates uniformly across the entire thread block. Otherwise, execution may hang or produce unintended side effects." On laptopone, 1 000 003 integers, three runs each:

```
{REDUCE_RUN}
```

With the barrier, right every time. Without it, every block wrong and a different total each run. The CPU launcher, which runs one thread after another, needed a schedule written for it to show the same bug: `{TREE_RUN}`.
"#
    ))
    .figure(
        fig("kern-reduce").set("barrier", 1),
        "A model of one block summing 16 values in shared memory with 8 threads, by a tree: in each level, thread t adds the value a stride away (8, then 4, 2, 1) if t is below the stride. Press Step for each step of time. The model splits the 8 threads into two groups of 4 standing for two warps (a real warp is 32 threads, shrunk here to fit). With the barrier, every level waits for the one before. Without it, the model lets the first group run one level ahead of the second: one of the schedules the hardware may choose. A cell outlined is written in that step; a cell marked bad was read before the value it should have held was written.",
    )
    .goal(
        "nobarrier",
        "Take the barrier out and run the sum to the end so that it comes out wrong.",
        fig("kern-reduce").set("barrier", 1),
        "barrier=0&done=1&right=0",
        &format!(
            "With 1 to 16, the block gives {} instead of 136. In level 1, threads 4 to 7 (the second group) should add elements 12 to 15 into 4 to 7. Without the barrier the first group is a level ahead: in level 2 its threads read elements 4 to 7 before the second group has added to them, so 13 + 14 + 15 + 16 = 58 never reaches the total.\n\nWith zeros at the end the same race gives the right answer, because the values it loses are 0: a race that a test passes. Put the barrier back and it is right in four levels, log₂ 16, for any data. On laptopone, without it, all 3 907 blocks were wrong.",
            wrong_sum
        ),
    )
    .hint("Turn the barrier off, keep the data 1 to 16, and step to the end. Which values does the first group read too early?")
    .text(
        r#"
**When not to write a kernel.** Most of the time someone has written it better, and the toolkit includes it:

- **cuBLAS** for the matrix product: "an implementation of BLAS (Basic Linear Algebra Subprograms) on top of the NVIDIA CUDA runtime" (cuBLAS v13.2), with `cublas<t>gemm()` (its 2.7.1) and SAXPY itself as `cublas<t>axpy()` (2.5.4). It is in the environment above; link with `-lcublas -Xlinker -rpath,$CUDA_ENV/lib`, the record of the install found, since it is a shared library the system loader does not know.
- **cuDNN** for convolutions, the library PyTorch's wheels carry (the first lesson read 9.26.0.51 for PyTorch 2.15). Not installed here, and its documentation was not read for this lesson.
- **Thrust** and **CUB** for reductions, scans and sorts: the CCCL README calls Thrust "the C++ parallel algorithms library" and CUB "a lower-level, CUDA-specific library" with block-wide primitives such as `cub::BlockReduce`; the toolkit "includes the CCCL headers" (CCCL 3.2 for CUDA 13.2), and `nvcc` finds them. `thrust::reduce(thrust::device, dx, dx + n, 0)` gave 6 000 000 above, in one line.

From Python, the shortest road to a kernel you wrote is **CuPy**'s `RawKernel` ("you can define kernels from raw CUDA source"; launched as `add_kernel((5,), (5,), (x1, x2, y))`, "grid, block and arguments"; CuPy's documentation, newest release 14.2.0) or **Numba-CUDA**'s `@cuda.jit`, which writes the kernel in Python and launches it as `increment_by_one[blockspergrid, threadsperblock](an_array)`, with `cuda.grid(1)` for the index (numba-cuda 0.30.4, whose PyPI page says it "is in maintenance mode" and points new work to Numba-CUDA-MLIR). For PyTorch, a kernel becomes an operator by the tutorial *Custom C++ and CUDA Operators* (2.15): registered with `TORCH_LIBRARY` (or `STABLE_TORCH_LIBRARY` for the stable ABI, which the tutorial shows first), its example a `muladd_kernel`. None of these is installed for the course, and none was run.

**And from Rust.** Read on 10 December 2026, each from its own repository. **cudarc** (crate 0.19.10, 24 September 2026), "Safe rust wrapper around CUDA toolkit", supports CUDA 11.4 to 13.4 and drives the GPU from Rust: its README compiles a kernel written in CUDA C++, held in a Rust string, with NVRTC at run time (`cudarc::nvrtc::compile_ptx`), loads it, and launches it with a launch builder inside `unsafe`. **Rust-CUDA**, which compiles Rust itself to PTX, says that it "is being rebooted" and is "still in early development", "Expect bugs, safety issues, and things that don't work." **rust-gpu** compiles Rust to SPIR-V for Vulkan's shaders and is "not yet production-ready"; it is not a CUDA route. So in practice you drive the GPU from Rust with cudarc and write the kernel in CUDA C++, as this lesson did. Nothing here was installed or run.
"#,
    )
    .task(&format!(
        r#"
Run this lesson's programs on laptopone, in a folder of your own, with the toolkit's `env.sh` sourced. Save `saxpy.cu` from above and `errors.cu` and `timing.cu` from here; `hist.cu`, `reduce.cu` and `matmul.cu` wrap the kernels shown above in a host program of the same shape as `saxpy.cu` (write them: allocate, copy, launch, copy back, compare).

`errors.cu`:

```cpp
{ERRORS_CU}
```

`timing.cu`:

```cpp
{TIMING_CU}
```

```bash
. ~/cuda/env.sh
nvidia-smi                                   # nothing else on the GPU?
cat /sys/class/power_supply/A*/online        # 1: on mains power
nvcc -O2 -arch=sm_86 -o saxpy saxpy.cu && ./saxpy && ./saxpy 0
nvcc -O2 -arch=sm_86 -fmad=false -o saxpy-nofma saxpy.cu && ./saxpy-nofma
nvcc -O2 -arch=sm_86 -o errors errors.cu
for part in config wild overrun overrun5; do ./errors $part; CUDA_LAUNCH_BLOCKING=1 ./errors $part; done
nvcc -O2 -arch=sm_86 -o timing timing.cu && for r in 1 2 3 4 5; do ./timing; done
```

Write down: how many SAXPY elements equal the CPU with and without `-fmad=false`; the line at which `wild`'s error appears with and without blocking launches; how many elements of `e` the overruns change on your run (the allocator may place `e` elsewhere); and the median and spread of the three timings over five runs. Then make a deliberate error of your own (a launch of 0 blocks, a kernel that writes through a null pointer) and predict the line before you run it.
"#
    ))
    .text(
        r#"
**What you can do now**

- Install the CUDA Toolkit into a folder of your own with micromamba, without root, and say which driver it needs and which routes would change the system.
- Write a kernel and its host program: allocate, copy, launch with a grid for n, synchronise, copy back, free, and mark helper functions `__device__` or `__host__ __device__`.
- Say what `nvcc` does with a `.cu` file and why `-arch=sm_86`.
- Check every call, find a refused launch at once and a fault in a kernel at a later call, pin it down with `CUDA_LAUNCH_BLOCKING=1`, and know that after a fault only a new process helps.
- Time a kernel with events or a synchronised clock, never a bare clock around the launch.
- Test a kernel against the CPU at awkward sizes with a tolerance you can justify, and know that a write out of bounds may pass silently and Compute Sanitizer finds it.
- Repair a histogram's race with atomics, private counts or sorting, and count the atomic operations each costs.
- Sum in a tree with a barrier at every level, and say when cuBLAS, cuDNN or Thrust should replace your own kernel.

Next: Coalescing, occupancy and other reasons a kernel is slow.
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
fn is(want: &str, have: u64) -> bool {
    want.parse::<u64>().is_ok_and(|w| w == have)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// A whole number as it is read.
fn num(n: u32) -> String {
    grouped(u128::from(n))
}

// The launch over an array.

/// The block sizes offered.
const SIZES: [u32; 6] = [32, 64, 128, 256, 512, 1024];
/// The model's allocation unit, in floats: 4 KiB.
const SLOT: u32 = 1024;
/// The second array's length, in floats.
const Z_LEN: u32 = 1024;

/// A one-dimensional launch over `y`, with `z` after it in memory.
#[derive(Clone, Debug)]
pub struct Launch {
    n: u32,
    block: usize,
    grid: u32,
    guard: bool,
}

/// What a launch did.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tally {
    launched: u32,
    written: u32,
    missed: u32,
    idle: u32,
    /// Writes past `y` that stay in its allocation.
    spare: u32,
    /// Writes that land in `z`.
    into_z: u32,
    /// Writes past `z`, to addresses of nothing.
    fault: bool,
    /// A grid of 0 blocks.
    refused: bool,
}

impl Launch {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            n: stop(spec.number("n", 1000.0), 0, 1100),
            block: stop(spec.number("block", 3.0), 0, 5) as usize,
            grid: stop(spec.number("grid", 3.0), 0, 64),
            guard: spec.number("guard", 1.0) != 0.0,
        }
    }

    fn size(&self) -> u32 {
        SIZES[self.block]
    }

    /// Where `y`'s allocation ends, in floats.
    fn slot_end(&self) -> u32 {
        self.n.div_ceil(SLOT).max(1) * SLOT
    }

    fn tally(&self) -> Tally {
        let launched = self.grid * self.size();
        if self.grid == 0 {
            return Tally {
                launched: 0,
                written: 0,
                missed: self.n,
                idle: 0,
                spare: 0,
                into_z: 0,
                fault: false,
                refused: true,
            };
        }
        let written = launched.min(self.n);
        let past = launched - written;
        let (idle, oob) = if self.guard { (past, 0) } else { (0, past) };
        let spare = oob.min(self.slot_end() - self.n);
        let into_z = (oob - spare).min(Z_LEN);
        Tally {
            launched,
            written,
            missed: self.n - written,
            idle,
            spare,
            into_z,
            fault: oob > spare + into_z,
            refused: false,
        }
    }

    fn right(&self) -> bool {
        let t = self.tally();
        !t.refused && t.missed == 0 && t.spare == 0 && t.into_z == 0 && !t.fault
    }

    /// Right, with the fewest blocks of this size.
    fn fewest(&self) -> bool {
        self.right() && self.grid == self.n.div_ceil(self.size()).max(1)
    }
}

impl Figure for Launch {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let t = self.tally();
        let slot = self.slot_end();
        let total = f64::from(slot + Z_LEN + SLOT / 2);
        let (x0, w) = (70.0, 322.0);
        let at = |e: u32| x0 + w * (f64::from(e) / total).min(1.0);
        let span = |svg: &mut Svg, from: u32, to: u32, y: f64, class: &str| {
            if to > from {
                let (a, b) = (at(from), at(to));
                if b > a {
                    svg.rect((a, y, (b - a).max(1.0), 22.0), 0.0, class);
                }
            }
        };
        // Memory.
        svg.text((8.0, 36.0), "lf-small lf-bold", "memory");
        span(&mut svg, 0, self.n, 20.0, "lf-c1");
        span(&mut svg, self.n, slot, 20.0, "lf-soft");
        span(&mut svg, slot, slot + Z_LEN, 20.0, "lf-c3");
        svg.rect(
            (at(slot + Z_LEN), 20.0, x0 + w - at(slot + Z_LEN), 22.0),
            0.0,
            "lf-box",
        );
        let mid = |a: u32, b: u32| (at(a) + at(b)) / 2.0;
        if at(self.n) - at(0) > 14.0 {
            svg.text((mid(0, self.n), 56.0), "lf-mid lf-small", "y");
        }
        if at(slot) - at(self.n) > 40.0 {
            svg.text(
                (mid(self.n, slot), 56.0),
                "lf-mid lf-small lf-muted",
                "spare",
            );
        }
        svg.text((mid(slot, slot + Z_LEN), 56.0), "lf-mid lf-small", "z");
        svg.text((x0 + w, 56.0), "lf-end lf-small lf-muted", "nothing");
        // Writes.
        svg.text((8.0, 86.0), "lf-small lf-bold", "writes");
        svg.rect((x0, 70.0, w, 22.0), 0.0, "lf-box");
        span(&mut svg, 0, t.written, 70.0, "lf-fill-good");
        span(&mut svg, t.written, self.n, 70.0, "lf-fill-bad");
        span(&mut svg, self.n, self.n + t.spare, 70.0, "lf-fill-warn");
        span(&mut svg, slot, slot + t.into_z, 70.0, "lf-fill-bad");
        if t.fault {
            svg.rect(
                (at(slot + Z_LEN), 70.0, x0 + w - at(slot + Z_LEN), 22.0),
                0.0,
                "lf-fill-bad",
            );
        }
        // Threads.
        svg.text((8.0, 128.0), "lf-small lf-bold", "threads");
        svg.rect((x0, 112.0, w, 22.0), 0.0, "lf-box");
        let busy = t.launched.min(self.n);
        span(&mut svg, 0, busy, 112.0, "lf-c2");
        span(
            &mut svg,
            busy,
            t.launched,
            112.0,
            if self.guard {
                "lf-soft"
            } else {
                "lf-fill-warn"
            },
        );
        if f64::from(t.launched) > total {
            svg.text(
                (x0 + w, 150.0),
                "lf-end lf-small lf-muted",
                "more threads, off the scale",
            );
        }
        for b in 1..self.grid {
            let e = b * self.size();
            if f64::from(e) < total && at(e) - at(e - self.size()) > 3.0 {
                svg.line((at(e), 112.0), (at(e), 134.0), "lf-rule");
            }
        }
        // Numbers.
        let line = |svg: &mut Svg, y: f64, class: &str, s: &str| {
            svg.text((8.0, y), class, s);
        };
        if t.refused {
            line(
                &mut svg,
                178.0,
                "lf-small",
                "a grid of 0 blocks: nothing is launched",
            );
        } else {
            line(
                &mut svg,
                178.0,
                "lf-small",
                &format!(
                    "{} threads: {} of {}",
                    num(t.launched),
                    counted(self.grid as usize, "block", "blocks"),
                    num(self.size())
                ),
            );
        }
        line(
            &mut svg,
            198.0,
            "lf-small",
            &format!(
                "{} of {} elements written, {} missed",
                num(t.written),
                num(self.n),
                num(t.missed)
            ),
        );
        let third = if self.guard {
            format!(
                "guard on: {} idle",
                counted(t.idle as usize, "thread", "threads")
            )
        } else {
            format!(
                "guard off: {} in spare bytes, {} in z{}",
                num(t.spare),
                num(t.into_z),
                if t.fault { ", more past z" } else { "" }
            )
        };
        line(&mut svg, 218.0, "lf-small", &third);
        let (class, verdict) = if t.refused {
            ("lf-bold lf-bad", "launch refused: invalid argument")
        } else if t.fault {
            ("lf-bold lf-bad", "illegal address: a later call reports it")
        } else if t.into_z > 0 {
            ("lf-bold lf-bad", "z overwritten, and no error at all")
        } else if t.missed > 0 {
            ("lf-bold lf-bad", "elements missed, and no error at all")
        } else if t.spare > 0 {
            ("lf-bold lf-warn", "right by luck: writes past y, unseen")
        } else {
            ("lf-bold lf-good", "right")
        };
        line(&mut svg, 248.0, class, verdict);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<String> = SIZES.iter().map(|s| s.to_string()).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        vec![
            slider("n", "n", (0.0, 1100.0, 1.0), f64::from(self.n), num(self.n)),
            pick("block", "Threads a block", &names, self.block),
            slider(
                "grid",
                "Blocks",
                (0.0, 64.0, 1.0),
                f64::from(self.grid),
                counted(self.grid as usize, "block", "blocks"),
            ),
            toggle("guard", "Guard if (i < n)", self.guard),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("n") {
            self.n = stop(v, 0, 1100);
        }
        if let Some(v) = action.set("grid") {
            self.grid = stop(v, 0, 64);
        }
        if let Some(i) = action.picked("block") {
            self.block = i.min(SIZES.len() - 1);
        }
        if action.pressed() == Some("guard") {
            self.guard = !self.guard;
        }
    }

    fn readout(&self) -> String {
        let t = self.tally();
        if t.refused {
            return format!(
                "A grid of 0 blocks over {} elements is refused: cudaGetLastError returns cudaErrorInvalidValue and nothing is written.",
                num(self.n)
            );
        }
        let tail = if self.guard {
            format!("{} idle behind the guard", num(t.idle))
        } else {
            format!(
                "with no guard, {} writes past y land in its spare bytes and {} in z{}",
                num(t.spare),
                num(t.into_z),
                if t.fault {
                    ", and the rest reach addresses of nothing, an illegal address"
                } else {
                    ""
                }
            )
        };
        format!(
            "{} blocks of {} launch {} threads for {} elements: {} written, {} missed, {}.",
            self.grid,
            self.size(),
            num(t.launched),
            num(self.n),
            num(t.written),
            num(t.missed),
            tail
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let t = self.tally();
        all_wanted(goal, |key, want| match key {
            "n" => is(want, u64::from(self.n)),
            "right" => flag(want, self.right()),
            "fewest" => flag(want, self.fewest()),
            "guard" => flag(want, self.guard),
            "corrupt" => flag(want, t.into_z > 0),
            "fault" => flag(want, t.fault),
            "refused" => flag(want, t.refused),
            _ => false,
        })
    }
}

// Where an error surfaces.

/// What a line returned.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ret {
    /// A launch: no value.
    Nothing,
    Success,
    InvalidValue,
    IllegalAddress,
}

impl Ret {
    fn name(self) -> &'static str {
        match self {
            Self::Nothing => "(no value)",
            Self::Success => "cudaSuccess",
            Self::InvalidValue => "InvalidValue",
            Self::IllegalAddress => "IllegalAddress",
        }
    }

    fn error(self) -> bool {
        matches!(self, Self::InvalidValue | Self::IllegalAddress)
    }
}

/// The host program's lines; line 1 depends on the bug.
const LINES: [&str; 8] = [
    "cudaMalloc(&d, bytes);",
    "",
    "fill<<<4, 256>>>(d, n, 3.0f);",
    "cudaGetLastError();",
    "cudaMemcpy(h, d, bytes, D2H);",
    "cudaGetLastError();",
    "cudaGetLastError();",
    "cudaMalloc(&e, bytes);",
];
/// The guesses offered: which line first returns an error.
const GUESSES: [&str; 7] = ["?", "0", "3", "4", "5", "6", "7"];
/// A kernel's length, in ticks.
const KERNEL_TICKS: u32 = 3;

/// One executed line.
#[derive(Clone, Copy, Debug)]
struct Done {
    ret: Ret,
}

/// A kernel on the GPU's time line.
#[derive(Clone, Copy, Debug)]
struct Run {
    name: &'static str,
    start: u32,
    end: u32,
    ran: bool,
}

/// The whole program, worked out.
#[derive(Clone, Debug)]
struct Trace {
    lines: Vec<Done>,
    kernels: Vec<Run>,
    fault: Option<u32>,
    /// The host's clock after each line.
    after: Vec<u32>,
}

/// Errors.cu's host side, stepped line by line.
#[derive(Clone, Debug)]
pub struct Async {
    blocking: bool,
    /// 0: a kernel that faults; 1: a launch with too many threads.
    bug: usize,
    guess: usize,
    /// Lines executed.
    pc: usize,
}

impl Async {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            blocking: spec.number("blocking", 0.0) != 0.0,
            bug: stop(spec.number("bug", 0.0), 0, 1) as usize,
            guess: stop(spec.number("guess", 0.0), 0, 6) as usize,
            pc: 0,
        }
    }

    fn line(&self, i: usize) -> &'static str {
        if i == 1 {
            if self.bug == 0 {
                "wild<<<4, 256>>>(d, n);"
            } else {
                "fill<<<4, 2048>>>(d, n, 1.0f);"
            }
        } else {
            LINES[i]
        }
    }

    /// The program run to its end by the model's rules.
    fn trace(&self) -> Trace {
        let mut t = 0u32;
        let mut gpu_free = 0u32;
        let mut state = Ret::Success;
        let mut noticed = false;
        let mut fault: Option<u32> = None;
        let mut lines = Vec::new();
        let mut kernels = Vec::new();
        let mut after = Vec::new();
        // A fault that has happened by `now` is noticed once: it sets the state.
        let notice = |now: u32, fault: Option<u32>, noticed: &mut bool, state: &mut Ret| {
            if !*noticed && fault.is_some_and(|f| f <= now) {
                *noticed = true;
                *state = Ret::IllegalAddress;
            }
        };
        for i in 0..8 {
            let ret = match i {
                0 => {
                    t += 1;
                    Ret::Success
                }
                1 | 2 => {
                    let refused = i == 1 && self.bug == 1;
                    notice(t, fault, &mut noticed, &mut state);
                    if refused {
                        state = Ret::InvalidValue;
                        t += 1;
                    } else {
                        let begin = t.max(gpu_free);
                        let end = begin + KERNEL_TICKS;
                        let ran = fault.is_none_or(|f| begin < f) && !noticed;
                        let name = if i == 1 { "wild" } else { "fill" };
                        kernels.push(Run {
                            name,
                            start: begin,
                            end,
                            ran,
                        });
                        if ran {
                            gpu_free = end;
                            if name == "wild" {
                                fault = Some(end);
                            }
                        }
                        t = if self.blocking && ran {
                            (t + 1).max(end)
                        } else {
                            t + 1
                        };
                        notice(t, fault, &mut noticed, &mut state);
                    }
                    Ret::Nothing
                }
                3 | 5 | 6 => {
                    notice(t, fault, &mut noticed, &mut state);
                    let r = state;
                    state = Ret::Success;
                    t += 1;
                    r
                }
                4 => {
                    // The copy back waits for every kernel queued before it.
                    let wait = fault.map_or(gpu_free, |f| f.min(gpu_free));
                    t = t.max(wait);
                    notice(t, fault, &mut noticed, &mut state);
                    t += 1;
                    if noticed {
                        state = Ret::IllegalAddress;
                        Ret::IllegalAddress
                    } else {
                        Ret::Success
                    }
                }
                _ => {
                    notice(t, fault, &mut noticed, &mut state);
                    t += 1;
                    if noticed {
                        state = Ret::IllegalAddress;
                        Ret::IllegalAddress
                    } else {
                        Ret::Success
                    }
                }
            };
            lines.push(Done { ret });
            after.push(t);
        }
        Trace {
            lines,
            kernels,
            fault,
            after,
        }
    }

    /// The first line that returns an error.
    fn first_error(&self) -> Option<usize> {
        self.trace().lines.iter().position(|d| d.ret.error())
    }

    fn guessed_line(&self) -> Option<usize> {
        GUESSES[self.guess].parse().ok()
    }

    fn done(&self) -> bool {
        self.pc >= 8
    }

    fn right(&self) -> bool {
        self.done() && self.guessed_line().is_some() && self.guessed_line() == self.first_error()
    }
}

impl Figure for Async {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let tr = self.trace();
        svg.text((8.0, 16.0), "lf-small lf-bold", "host thread");
        svg.text((392.0, 16.0), "lf-end lf-small lf-bold", "returned");
        for (i, done) in tr.lines.iter().enumerate() {
            let y = 40.0 + 24.0 * i as f64;
            if i == self.pc {
                svg.rect((4.0, y - 15.0, 392.0, 21.0), 3.0, "lf-soft");
            }
            if self.guessed_line() == Some(i) {
                svg.rect((4.0, y - 15.0, 392.0, 21.0), 3.0, "lf-box lf-chosen");
            }
            svg.text((12.0, y), "lf-small lf-muted", &i.to_string());
            svg.text((28.0, y), "lf-small lf-mono", self.line(i));
            if i < self.pc {
                let r = done.ret;
                let class = match r {
                    Ret::Nothing => "lf-end lf-small lf-muted",
                    Ret::Success => "lf-end lf-small lf-good",
                    _ => "lf-end lf-small lf-bad lf-bold",
                };
                svg.text((392.0, y), class, r.name());
            }
        }
        // The GPU's time line.
        let (x0, x1) = (50.0, 392.0);
        let last = tr.after.last().copied().unwrap_or(1).max(12);
        let tx = |tick: u32| x0 + (x1 - x0) * f64::from(tick) / f64::from(last);
        svg.text((8.0, 260.0), "lf-small lf-bold", "GPU");
        svg.rect((x0, 244.0, x1 - x0, 24.0), 0.0, "lf-box");
        for k in &tr.kernels {
            // A kernel appears once the line that launches it has run.
            let line = if k.name == "wild" { 1 } else { 2 };
            if self.pc <= line {
                continue;
            }
            if k.ran {
                let end = tr.fault.filter(|_| k.name == "wild").unwrap_or(k.end);
                svg.rect(
                    (tx(k.start), 244.0, tx(end) - tx(k.start), 24.0),
                    0.0,
                    "lf-c2",
                );
                svg.text(
                    ((tx(k.start) + tx(end)) / 2.0, 260.0),
                    "lf-mid lf-small",
                    k.name,
                );
            } else {
                svg.text(
                    ((tx(k.start) + tx(k.end)) / 2.0, 260.0),
                    "lf-mid lf-small lf-muted",
                    &format!("{}: not run", k.name),
                );
            }
        }
        if let Some(f) = tr.fault
            && self.pc > 1
        {
            svg.line((tx(f), 240.0), (tx(f), 272.0), "lf-bad-line");
            svg.text((tx(f), 286.0), "lf-mid lf-small lf-bad", "fault");
        }
        let now = if self.pc == 0 {
            0
        } else {
            tr.after[self.pc - 1]
        };
        svg.line((tx(now), 238.0), (tx(now), 272.0), "lf-accent-line");
        svg.text((tx(now), 234.0), "lf-mid lf-small lf-accent", "host");
        svg.text(
            (8.0, 306.0),
            "lf-small lf-muted",
            &format!(
                "CUDA_LAUNCH_BLOCKING={}; tick {now}; a call takes 1, a kernel {KERNEL_TICKS}",
                u8::from(self.blocking)
            ),
        );
        let verdict = match (self.done(), self.guessed_line()) {
            (false, None) => "pick a line before you step".to_owned(),
            (false, Some(g)) => format!("your guess: line {g}"),
            (true, g) => match (self.first_error(), g) {
                (Some(e), Some(g)) if e == g => {
                    format!("first error at line {e}: your guess was right")
                }
                (Some(e), _) => format!("first error at line {e}"),
                (None, _) => "no line returned an error".to_owned(),
            },
        };
        svg.text((8.0, 326.0), "lf-small lf-bold", &verdict);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "bug",
                "Bug",
                &["kernel faults", "too many threads"],
                self.bug,
            ),
            toggle("blocking", "CUDA_LAUNCH_BLOCKING=1", self.blocking),
            pick("guess", "First error at line", &GUESSES, self.guess),
            button("step", if self.done() { "Again" } else { "Step" }, true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("bug") {
            self.bug = i.min(1);
            self.pc = 0;
        }
        if let Some(i) = action.picked("guess") {
            self.guess = i.min(GUESSES.len() - 1);
            self.pc = 0;
        }
        match action.pressed() {
            Some("blocking") => {
                self.blocking = !self.blocking;
                self.pc = 0;
            }
            Some("step") => {
                self.pc = if self.done() { 0 } else { self.pc + 1 };
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let tr = self.trace();
        let mode = if self.blocking {
            "with blocking launches"
        } else {
            "with asynchronous launches"
        };
        if self.pc == 0 {
            return format!(
                "The program has not started, {mode}; {}.",
                match self.guessed_line() {
                    Some(g) => format!("your guess is that line {g} first returns an error"),
                    None => "no guess yet".to_owned(),
                }
            );
        }
        let i = self.pc - 1;
        let r = tr.lines[i].ret;
        let what = if r == Ret::Nothing {
            "returned nothing, as a launch does".to_owned()
        } else {
            format!("returned {}", r.name())
        };
        format!(
            "Line {i}, {}, {what}, {mode}; the host is at tick {}{}.",
            self.line(i),
            tr.after[i],
            if self.done() {
                match self.first_error() {
                    Some(e) => format!("; the first error came at line {e}"),
                    None => "; no line returned an error".to_owned(),
                }
            } else {
                String::new()
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "bug" => want == if self.bug == 0 { "fault" } else { "config" },
            "blocking" => flag(want, self.blocking),
            "done" => flag(want, self.done()),
            "right" => flag(want, self.right()),
            _ => false,
        })
    }
}

// The histogram.

/// The data sets: 16 elements, a bin each.
const HIST_DATA: [[u8; 16]; 3] = [
    [0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3],
    [0, 0, 1, 0, 0, 2, 0, 0, 0, 3, 0, 0, 1, 0, 0, 0],
    [2; 16],
];
const HIST_NAMES: [&str; 3] = ["spread", "skewed", "one bin"];
const MODES: [&str; 3] = ["plain", "atomic", "private"];

/// 16 elements counted into 4 bins by two blocks of 8.
#[derive(Clone, Debug)]
pub struct Hist {
    data: [u8; 16],
    preset: usize,
    mode: usize,
    overlap: bool,
}

impl Hist {
    pub fn new(spec: &FigureSpec) -> Self {
        let preset = stop(spec.number("data", 0.0), 0, 2) as usize;
        Self {
            data: HIST_DATA[preset],
            preset,
            mode: stop(spec.number("mode", 1.0), 0, 2) as usize,
            overlap: spec.number("overlap", 1.0) != 0.0,
        }
    }

    fn truth(&self) -> [u32; 4] {
        let mut t = [0; 4];
        for &b in &self.data {
            t[b as usize] += 1;
        }
        t
    }

    /// Whether block `blk` has an element in bin `b`.
    fn touches(&self, blk: usize, b: usize) -> bool {
        self.data[blk * 8..blk * 8 + 8]
            .iter()
            .any(|&x| x as usize == b)
    }

    fn counts(&self) -> [u32; 4] {
        if self.mode != 0 {
            return self.truth();
        }
        let mut c = [0; 4];
        for (b, count) in c.iter_mut().enumerate() {
            let blocks = (0..2).filter(|&blk| self.touches(blk, b)).count() as u32;
            *count = if self.overlap { blocks.min(1) } else { blocks };
        }
        c
    }

    fn lost(&self) -> u32 {
        16 - self.counts().iter().sum::<u32>()
    }

    pub fn global_atomics(&self) -> u32 {
        match self.mode {
            0 => 0,
            1 => 16,
            _ => 2 * 4,
        }
    }

    fn shared_atomics(&self) -> u32 {
        if self.mode == 2 { 16 } else { 0 }
    }

    /// The most atomic additions on one global address.
    fn queue(&self) -> u32 {
        match self.mode {
            0 => 0,
            1 => self.truth().into_iter().max().unwrap_or(0),
            _ => 2,
        }
    }
}

impl Figure for Hist {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for blk in 0..2 {
            let y = 30.0 + 48.0 * blk as f64;
            svg.text((8.0, y + 20.0), "lf-small lf-bold", &format!("block {blk}"));
            for t in 0..8 {
                let i = blk * 8 + t;
                let x = 72.0 + 40.0 * t as f64;
                let b = self.data[i];
                svg.text(
                    (x + 17.0, y - 4.0),
                    "lf-mid lf-small lf-muted",
                    &format!("t{t}"),
                );
                svg.hit(
                    &format!("el:{i}"),
                    &format!("Element {i}, in bin {b}: press to change"),
                    |s| {
                        s.rect((x, y, 34.0, 28.0), 4.0, &format!("lf-bit lf-c{}", b + 1));
                        s.text(
                            (x + 17.0, y + 19.0),
                            "lf-mid lf-small lf-mono",
                            &format!("b{b}"),
                        );
                    },
                );
            }
        }
        let (base, scale) = (248.0, 6.5);
        for (b, (count, truth)) in self.counts().into_iter().zip(self.truth()).enumerate() {
            let x = 40.0 + 92.0 * b as f64;
            let th = f64::from(truth) * scale;
            let ch = f64::from(count) * scale;
            svg.rect((x, base - th, 48.0, th.max(0.5)), 0.0, "lf-box");
            let class = if count == truth {
                "lf-fill-good"
            } else {
                "lf-fill-bad"
            };
            if ch > 0.0 {
                svg.rect((x + 8.0, base - ch, 32.0, ch), 0.0, class);
            }
            svg.text(
                (x + 24.0, base + 16.0),
                "lf-mid lf-small lf-bold",
                &format!("bin {b}"),
            );
            svg.text(
                (x + 24.0, base + 31.0),
                "lf-mid lf-small",
                &format!("{count} of {truth}"),
            );
        }
        svg.line((24.0, base), (392.0, base), "lf-rule");
        let info = match self.mode {
            0 => format!(
                "plain: {} lost, no atomic additions",
                counted(self.lost() as usize, "increment", "increments")
            ),
            _ => format!(
                "{}: {} global and {} shared atomic adds, at most {} on one address",
                MODES[self.mode],
                self.global_atomics(),
                self.shared_atomics(),
                self.queue()
            ),
        };
        // Not bold: the longest line only just fits as it is.
        svg.text((8.0, 310.0), "lf-small", &info);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("mode", "Kernel", &MODES, self.mode),
            pick("data", "Data", &HIST_NAMES, self.preset),
            toggle("overlap", "Blocks overlap", self.overlap),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("mode") {
            self.mode = i.min(2);
        }
        if let Some(i) = action.picked("data") {
            self.preset = i.min(2);
            self.data = HIST_DATA[self.preset];
        }
        if action.pressed() == Some("overlap") {
            self.overlap = !self.overlap;
        }
        if let Some(i) = action.hit("el:").and_then(|s| s.parse::<usize>().ok())
            && i < 16
        {
            self.data[i] = (self.data[i] + 1) % 4;
        }
    }

    fn readout(&self) -> String {
        let c = self.counts();
        let t = self.truth();
        format!(
            "The {} kernel{} counts {}, {}, {} and {} against the truth {}, {}, {} and {}: {} lost, with {} atomic additions to global memory.",
            MODES[self.mode],
            if self.mode == 0 {
                if self.overlap {
                    ", blocks overlapping,"
                } else {
                    ", blocks one after the other,"
                }
            } else {
                ""
            },
            c[0],
            c[1],
            c[2],
            c[3],
            t[0],
            t[1],
            t[2],
            t[3],
            self.lost(),
            self.global_atomics()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "mode" => want == MODES[self.mode],
            "lost" => is(want, u64::from(self.lost())),
            "right" => flag(want, self.lost() == 0),
            "global" => is(want, u64::from(self.global_atomics())),
            "overlap" => flag(want, self.overlap),
            _ => false,
        })
    }
}

// The tree reduction.

const REDUCE_DATA: [[i64; 16]; 3] = [
    [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
    [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 0, 0, 0, 0],
    [3, 1, 4, 1, 5, 9, 2, 6, 5, 3, 5, 8, 9, 7, 9, 3],
];
const REDUCE_NAMES: [&str; 3] = ["1 to 16", "zeros at the end", "mixed"];

/// One addition: thread, level, the step it runs in, and its cells.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Add {
    thread: usize,
    level: usize,
    step: usize,
    dst: usize,
    src: usize,
    stale: bool,
}

/// A block of 8 threads summing 16 values by a tree.
#[derive(Clone, Debug)]
pub struct Reduce {
    data: usize,
    barrier: bool,
    /// Steps of time done.
    at: usize,
}

impl Reduce {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            data: stop(spec.number("data", 0.0), 0, 2) as usize,
            barrier: spec.number("barrier", 1.0) != 0.0,
            at: 0,
        }
    }

    /// Every addition, with the step it runs in: level L (stride 16 ÷ 2ᴸ)
    /// for each thread below the stride; without the barrier the second
    /// group of four runs one level behind the first.
    fn adds(&self) -> Vec<Add> {
        let mut out = Vec::new();
        for level in 1..=4 {
            let stride = 16 >> level;
            for t in 0..stride {
                let late = usize::from(!self.barrier && t >= 4);
                out.push(Add {
                    thread: t,
                    level,
                    step: level + late,
                    dst: t,
                    src: t + stride,
                    stale: false,
                });
            }
        }
        let copy = out.clone();
        for a in &mut out {
            a.stale = copy
                .iter()
                .any(|b| b.dst == a.src && b.level < a.level && b.step >= a.step);
        }
        out
    }

    fn steps(&self) -> usize {
        self.adds().iter().map(|a| a.step).max().unwrap_or(0)
    }

    /// The values after `upto` steps: each step reads, then writes.
    fn values(&self, upto: usize) -> [i64; 16] {
        let mut x = REDUCE_DATA[self.data];
        let adds = self.adds();
        for step in 1..=upto {
            let before = x;
            for a in adds.iter().filter(|a| a.step == step) {
                x[a.dst] = before[a.dst] + before[a.src];
            }
        }
        x
    }

    fn truth(&self) -> i64 {
        REDUCE_DATA[self.data].iter().sum()
    }

    fn done(&self) -> bool {
        self.at >= self.steps()
    }

    pub fn finished_sum(&self) -> i64 {
        self.values(self.steps())[0]
    }
}

impl Figure for Reduce {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let adds = self.adds();
        let (x0, cw) = (16.0, 23.0);
        for row in 0..=self.steps() {
            let y = 26.0 + 52.0 * row as f64;
            let label = if row == 0 {
                "start: shared memory s[0..16]".to_owned()
            } else {
                let levels: Vec<usize> = {
                    let mut l: Vec<usize> = adds
                        .iter()
                        .filter(|a| a.step == row)
                        .map(|a| a.level)
                        .collect();
                    l.dedup();
                    l
                };
                let names: Vec<String> = levels
                    .iter()
                    .map(|l| format!("stride {}", 16 >> l))
                    .collect();
                format!(
                    "step {row}: {}{}",
                    names.join(" and "),
                    if self.barrier { ", then barrier" } else { "" }
                )
            };
            let shown = row <= self.at;
            svg.text(
                (8.0, y - 6.0),
                if shown {
                    "lf-small"
                } else {
                    "lf-small lf-muted"
                },
                &label,
            );
            let x = self.values(row.min(self.at));
            for (c, v) in x.into_iter().enumerate() {
                let cx = x0 + cw * c as f64;
                let written = row > 0 && adds.iter().any(|a| a.step == row && a.dst == c);
                let stale = row > 0 && adds.iter().any(|a| a.step == row && a.dst == c && a.stale);
                let class = if !shown {
                    "lf-soft"
                } else if stale {
                    "lf-bit lf-fill-bad"
                } else if written {
                    "lf-bit lf-chosen"
                } else {
                    "lf-box"
                };
                svg.rect((cx, y, cw - 2.0, 24.0), 3.0, class);
                if shown {
                    svg.text(
                        (cx + (cw - 2.0) / 2.0, y + 16.0),
                        if v.abs() >= 100 {
                            "lf-mid lf-tiny lf-mono"
                        } else {
                            "lf-mid lf-small lf-mono"
                        },
                        &v.to_string(),
                    );
                }
            }
        }
        let sum = self.values(self.at)[0];
        let line = if self.done() {
            if sum == self.truth() {
                format!("s[0] = {sum}, the true sum: right")
            } else {
                format!("s[0] = {sum}, but the true sum is {}: wrong", self.truth())
            }
        } else {
            format!(
                "s[0] = {sum} after {} of {}",
                counted(self.at, "step", "steps"),
                self.steps()
            )
        };
        svg.text(
            (8.0, 310.0),
            if self.done() && sum != self.truth() {
                "lf-small lf-bold lf-bad"
            } else {
                "lf-small lf-bold"
            },
            &line,
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("barrier", "__syncthreads() between levels", self.barrier),
            pick("data", "Values", &REDUCE_NAMES, self.data),
            button("step", if self.done() { "Again" } else { "Step" }, true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("data") {
            self.data = i.min(2);
            self.at = 0;
        }
        match action.pressed() {
            Some("barrier") => {
                self.barrier = !self.barrier;
                self.at = 0;
            }
            Some("step") => {
                self.at = if self.done() { 0 } else { self.at + 1 };
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let stale = self
            .adds()
            .iter()
            .filter(|a| a.step <= self.at && a.stale)
            .count();
        format!(
            "{} the barrier, after {} of {}, s[0] holds {} and the true sum is {}; {} read a value too early so far.",
            if self.barrier { "With" } else { "Without" },
            counted(self.at, "step", "steps"),
            self.steps(),
            self.values(self.at)[0],
            self.truth(),
            counted(stale, "addition", "additions"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "barrier" => flag(want, self.barrier),
            "done" => flag(want, self.done()),
            "right" => flag(want, self.done() && self.values(self.at)[0] == self.truth()),
            "levels" => is(want, self.steps() as u64),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(f: &mut dyn Figure, id: &str) {
        f.act(&Action::Press(id.to_owned()));
    }

    #[test]
    fn the_lesson_holds_its_numbers() {
        let lesson = kernel();
        let steps = lesson.steps.len();
        let questions = lesson.questions().count();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert!((8..=10).contains(&questions), "{questions} questions");
        // The tolerance: (4095 + 12) × 2⁻²⁴.
        let tol = (4095.0 + 12.0) * 2f64.powi(-24) * 1e4;
        assert!((tol - 2.448).abs() < 0.001);
        // The two-dimensional index.
        assert_eq!((2 * 16 + 7) * 100 + 3 * 16 + 5, 3953);
        // The timing: 12 bytes an element over 2^24 elements in 1.109 ms.
        let gbs = 12.0 * f64::from(1u32 << 24) / 1.109e-3 / 1e9;
        assert!((gbs - 181.5).abs() < 0.5);
        assert!((1.109 / 0.003 - 370.0f64).abs() < 1.0);
        // The box sum: 3 × 2 blocks of 256 for 851 pixels.
        assert_eq!(
            37usize.div_ceil(16) * 23usize.div_ceil(16) * 256 - 37 * 23,
            685
        );
        // FMA: 2⁻²³ is the gap between floats in [1, 2).
        assert!((2f64.powi(-23) - 1.19e-7).abs() < 1e-9);
        // Saxpy's lost updates in four reruns.
        assert_eq!(1_048_576 - 1_048_153, 423);
        let text: String = lesson.steps.iter().map(|s| format!("{s:?}")).collect();
        assert!(text.contains("Next: Coalescing, occupancy and other reasons a kernel is slow."));
        for prefix in [
            "Threads, blocks, grids and the hardware under them",
            "GPU memory: global, shared, registers",
            "Host and device: transfers and pinned memory",
        ] {
            assert!(text.contains(prefix), "{prefix}");
        }
    }

    #[test]
    fn a_launch_counts_its_writes() {
        let mut f = Launch::new(&fig("kern-launch"));
        // 3 blocks of 256 for 1 000: 232 missed.
        let t = f.tally();
        assert_eq!(
            (t.launched, t.written, t.missed, t.idle),
            (768, 768, 232, 0)
        );
        assert!(!f.reached("n=1000&right=1&fewest=1"));
        f.act(&Action::Set("grid".into(), 4.0));
        assert!(f.reached("n=1000&right=1&fewest=1"));
        assert_eq!(f.tally().idle, 24);
        // The laptop's two overruns: 24 floats in spare bytes, then 256 in z.
        press(&mut f, "guard");
        let t = f.tally();
        assert_eq!((t.spare, t.into_z, t.fault), (24, 0, false));
        assert!(!f.right());
        f.act(&Action::Set("grid".into(), 5.0));
        let t = f.tally();
        assert_eq!((t.spare, t.into_z, t.fault), (24, 256, false));
        assert!(f.reached("corrupt=1&guard=0"));
        // Far past z: a fault.
        f.act(&Action::Set("grid".into(), 64.0));
        assert!(f.reached("fault=1"));
        // 0 blocks: refused.
        f.act(&Action::Set("grid".into(), 0.0));
        assert!(f.reached("refused=1"));
        // Every block size reaches the goal with its own grid.
        for (i, s) in SIZES.iter().enumerate() {
            let mut g = Launch::new(&fig("kern-launch").set("block", i));
            g.act(&Action::Set("grid".into(), f64::from(1000u32.div_ceil(*s))));
            assert!(g.reached("n=1000&right=1&fewest=1"), "{s}");
        }
        let drawn = f.draw();
        assert!(drawn.contains("memory") && drawn.contains("launch refused"));
        assert!(f.readout().contains("refused"));
    }

    fn run_to_end(f: &mut Async) {
        while !f.done() {
            press(f, "step");
        }
    }

    #[test]
    fn errors_surface_where_the_laptop_showed() {
        let rets = |bug: usize, blocking: bool| {
            let f = Async::new(
                &fig("kern-async")
                    .set("bug", bug)
                    .set("blocking", u8::from(blocking)),
            );
            f.trace().lines.iter().map(|d| d.ret).collect::<Vec<_>>()
        };
        use Ret::{IllegalAddress as Ill, InvalidValue as Inv, Nothing as No, Success as Ok_};
        // laptopone: ./errors wild
        assert_eq!(rets(0, false), vec![Ok_, No, No, Ok_, Ill, Ill, Ok_, Ill]);
        // CUDA_LAUNCH_BLOCKING=1 ./errors wild
        assert_eq!(rets(0, true), vec![Ok_, No, No, Ill, Ill, Ill, Ok_, Ill]);
        // A refused launch, either way.
        assert_eq!(rets(1, false), vec![Ok_, No, No, Inv, Ok_, Ok_, Ok_, Ok_]);
        assert_eq!(rets(1, true), vec![Ok_, No, No, Inv, Ok_, Ok_, Ok_, Ok_]);
        // The goal: guess line 4, then step to the end.
        let mut f = Async::new(&fig("kern-async"));
        assert!(!f.reached("bug=fault&blocking=0&right=1"));
        f.act(&Action::Pick("guess".into(), 3));
        assert_eq!(f.guessed_line(), Some(4));
        run_to_end(&mut f);
        assert!(f.reached("bug=fault&blocking=0&right=1"));
        assert!(f.draw().contains("IllegalAddress") && f.draw().contains("fault"));
        // Changing the guess starts again; a wrong guess is not right.
        f.act(&Action::Pick("guess".into(), 2));
        assert_eq!(f.pc, 0);
        run_to_end(&mut f);
        assert!(!f.right());
        press(&mut f, "blocking");
        run_to_end(&mut f);
        assert!(f.right(), "line 3 with blocking launches");
        assert!(f.readout().contains("first error came at line 3"));
    }

    #[test]
    fn histograms_lose_what_the_model_says() {
        let mut f = Hist::new(&fig("kern-hist"));
        assert_eq!(f.lost(), 0);
        assert_eq!(f.global_atomics(), 16);
        f.act(&Action::Pick("mode".into(), 0));
        // Spread, overlapping: each bin ends at 1.
        assert_eq!(f.counts(), [1, 1, 1, 1]);
        assert_eq!(f.lost(), 12);
        press(&mut f, "overlap");
        assert_eq!(f.lost(), 8);
        assert!(!f.reached("mode=plain&lost=15"));
        f.act(&Action::Pick("data".into(), 2));
        assert_eq!(f.lost(), 14);
        press(&mut f, "overlap");
        assert!(f.reached("mode=plain&lost=15"));
        // Private counts: right with 8 global atomics.
        f.act(&Action::Pick("mode".into(), 2));
        assert!(f.reached("right=1&global=8"));
        assert_eq!(f.queue(), 2);
        f.act(&Action::Pick("mode".into(), 1));
        assert_eq!(f.queue(), 16);
        // Pressing an element moves it to the next bin.
        f.act(&Action::Hit("el:0".into()));
        assert_eq!(f.data[0], 3);
        assert!(f.draw().contains(r#"data-hit="el:15""#));
        assert!(f.readout().contains("atomic kernel"));
    }

    #[test]
    fn a_tree_needs_its_barriers() {
        let mut f = Reduce::new(&fig("kern-reduce"));
        assert_eq!(f.steps(), 4);
        assert!(!f.reached("barrier=1&done=1&right=1&levels=4"));
        for _ in 0..4 {
            press(&mut f, "step");
        }
        assert!(f.reached("barrier=1&done=1&right=1&levels=4"));
        assert_eq!(f.values(4)[0], 136);
        assert!(f.adds().iter().all(|a| !a.stale));
        press(&mut f, "barrier");
        assert_eq!(f.at, 0);
        assert_eq!(f.steps(), 4);
        // The second group's level 1 runs in step 2, after the first group read.
        let stale: Vec<usize> = f.adds().iter().filter(|a| a.stale).map(|a| a.src).collect();
        assert_eq!(stale, vec![4, 5, 6, 7]);
        while !f.done() {
            press(&mut f, "step");
        }
        assert_eq!(f.finished_sum(), 136 - (13 + 14 + 15 + 16));
        assert!(f.reached("barrier=0&done=1&right=0"));
        // Zeros at the end hide the race.
        f.act(&Action::Pick("data".into(), 1));
        while !f.done() {
            press(&mut f, "step");
        }
        assert!(f.reached("barrier=0&done=1&right=1"));
        assert!(f.draw().contains("the true sum: right"));
    }

    #[test]
    fn the_cpu_launcher_agrees_with_the_figures() {
        // launch.rs: a tree over 512 values, 9 levels; the bad schedule.
        let vals: Vec<i64> = (0..512).map(|i| i % 13).collect();
        let truth: i64 = vals.iter().sum();
        assert_eq!(truth, 3052);
        let mut nb = vals.clone();
        for t in 0..256 {
            let mut stride = 256;
            while stride > 0 {
                if t < stride {
                    nb[t] += nb[t + stride];
                }
                stride /= 2;
            }
        }
        assert_eq!(nb[0], 56);
        // reduce.cu's truth: i % 13 over 1 000 003 integers.
        let big: i64 = (0..1_000_003i64).map(|i| i % 13).sum();
        assert_eq!(big, 6_000_000);
    }
}
