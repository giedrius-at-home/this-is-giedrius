//! Lesson 6: coalescing, occupancy and other reasons a kernel is slow.
//!
//! Its figures: the 32-byte sectors a warp's 32 loads touch, for an array
//! of structures, a structure of arrays, a stride or a scatter, with a
//! misalignment; the resident blocks and warps of an SM of compute
//! capability 8.6 from a kernel's threads a block, registers a thread and
//! shared memory a block, with the limit that binds; a kernel's FLOP and
//! bytes an element against a device's bandwidth and arithmetic peak, with
//! the bound on its time; and four kernels measured on laptopone, each to be
//! given its cause.
//!
//! The course's CUDA release is 13.2. Sources, all read on 10 December
//! 2026: NVIDIA's CUDA Programming Guide v13.2 from the documentation
//! archive (sections 2.2.4.1, 2.2.4.1.1, 2.2.4.2.1, 2.2.5, 2.2.7, and 5.1.3
//! with Tables 30 and 31); the CUDA C++ Best Practices Guide v13.2
//! (sections 9.2.1, 9.2.2, 10.2.1 to 10.2.1.4, 10.2.3.3, 11.1, 11.1.1,
//! 11.3, 11.4, 12.1, 12.1.4, 13.1); the CUDA Runtime API v13.2
//! (`cudaOccupancyMaxActiveBlocksPerMultiprocessor`); the cuBLAS
//! documentation v13.2 (1.1, 2.1.11, 2.2.9, 2.2.10); NVIDIA's GeForce RTX
//! 30 series laptops page (as read for the course's first lesson).
//!
//! Run for the lesson on laptopone (RTX 3050 Ti Laptop GPU, driver
//! 595.112.07, CUDA 13.2 Update 2, cuBLAS 13.4.1.3, `nvcc -O2 -arch=sm_86`;
//! PyTorch 2.15.0+cu132): `slow.cu` three times, `--resource-usage` on it,
//! `regs.cu` (the occupancy API against register counts) and `tiny.py`.
//! Run on the server: `slowcpu.rs`, the sector rule, the occupancy
//! arithmetic and the logic of the kernels on the CPU.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![slow()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "coal-warp" => Box::new(Warp::new(spec)),
        "coal-occupancy" => Box::new(Occ::new(spec)),
        "coal-roof" => Box::new(Roof::new(spec)),
        "coal-doctor" => Box::new(Doctor::new(spec)),
        _ => return None,
    })
}

/// The whole of `slow.cu`, as run on laptopone.
const SLOW_CU: &str = r###"// slow.cu: pairs of kernels that do the same work in a fast and a slow way, timed with events.
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>
#include <cublas_v2.h>
#include <cuda_runtime.h>

#define CHECK(call) do { cudaError_t e = (call); if (e != cudaSuccess) { \
    std::fprintf(stderr, "%s:%d: %s: %s\n", __FILE__, __LINE__, #call, cudaGetErrorString(e)); \
    std::exit(1); } } while (0)

static cudaEvent_t t0, t1;
static const int REPS = 9;

// One warm-up launch, then REPS timed ones: print the median, min and max in ms,
// and the useful bytes a second if `bytes` is given.
template <class F> float timeit(const char* name, double bytes, F launch)
{
    launch();
    CHECK(cudaGetLastError());
    CHECK(cudaDeviceSynchronize());
    std::vector<float> t;
    for (int r = 0; r < REPS; ++r) {
        CHECK(cudaEventRecord(t0));
        launch();
        CHECK(cudaEventRecord(t1));
        CHECK(cudaEventSynchronize(t1));
        float ms;
        CHECK(cudaEventElapsedTime(&ms, t0, t1));
        t.push_back(ms);
    }
    CHECK(cudaGetLastError());
    std::sort(t.begin(), t.end());
    float med = t[REPS / 2];
    std::printf("  %-30s %8.3f ms (min %.3f, max %.3f)", name, med, t[0], t[REPS - 1]);
    if (bytes > 0) std::printf("  %6.1f GB/s", bytes / med / 1e6);
    std::printf("\n");
    return med;
}

int occupancy(const void* kernel, int threads, size_t smem)
{
    int blocks;
    CHECK(cudaOccupancyMaxActiveBlocksPerMultiprocessor(&blocks, kernel, threads, smem));
    return blocks;
}

// ---- 1. Coalescing: a stride, and a scatter --------------------------------------------
__global__ void gather(const float* in, float* out, int n, int stride)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) out[i] = in[size_t(i) * stride];
}

__global__ void scatter(const float* in, float* out, int n)     // n a power of two
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    unsigned j = (unsigned(i) * 2654435761u) & unsigned(n - 1);  // a permutation of 0..n-1
    if (i < n) out[i] = in[j];
}

// ---- 2. Array of structures against structure of arrays --------------------------------
struct __align__(32) Particle { float x, y, z, vx, vy, vz, m, q; };   // 32 bytes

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

// ---- 3. The matrix product: x along the column, x along the row, tiled, cuBLAS ----------
__global__ void matmul(const float* A, const float* B, float* C, int n)
{
    int row = blockIdx.y * blockDim.y + threadIdx.y;
    int col = blockIdx.x * blockDim.x + threadIdx.x;
    if (row < n && col < n) {
        float sum = 0.0f;
        for (int k = 0; k < n; ++k) sum += A[row * n + k] * B[k * n + col];
        C[row * n + col] = sum;
    }
}

__global__ void matmulSwapped(const float* A, const float* B, float* C, int n)
{
    int row = blockIdx.x * blockDim.x + threadIdx.x;   // x along the row: neighbours a row apart
    int col = blockIdx.y * blockDim.y + threadIdx.y;
    if (row < n && col < n) {
        float sum = 0.0f;
        for (int k = 0; k < n; ++k) sum += A[row * n + k] * B[k * n + col];
        C[row * n + col] = sum;
    }
}

#define T 16
__global__ void matmulTiled(const float* A, const float* B, float* C, int n)
{
    __shared__ float sA[T][T];
    __shared__ float sB[T][T];
    int row = blockIdx.y * T + threadIdx.y;
    int col = blockIdx.x * T + threadIdx.x;
    float sum = 0.0f;
    for (int p = 0; p < n / T; ++p) {
        sA[threadIdx.y][threadIdx.x] = A[row * n + p * T + threadIdx.x];
        sB[threadIdx.y][threadIdx.x] = B[(p * T + threadIdx.y) * n + col];
        __syncthreads();
        for (int k = 0; k < T; ++k) sum += sA[threadIdx.y][k] * sB[k][threadIdx.x];
        __syncthreads();
    }
    C[row * n + col] = sum;
}

// ---- 4. Occupancy: one SAXPY, by block size and by shared memory held --------------------
__global__ void saxpy(int n, float a, const float* x, float* y)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) y[i] = a * x[i] + y[i];
}

__global__ void saxpyHeld(int n, float a, const float* x, float* y)
{
    extern __shared__ float held[];             // asked for at launch, never used
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) y[i] = a * x[i] + y[i];
    if (n < 0) held[threadIdx.x] = 0.0f;        // never true: keeps the array declared
}

// ---- 5. Divergence: two different loops behind one branch --------------------------------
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

// ---- 6. Transpose: naive, through a shared tile, through a padded one ---------------------
#define TILE 32
__global__ void copy2d(const float* a, float* b, int n)
{
    int x = blockIdx.x * TILE + threadIdx.x, y = blockIdx.y * TILE + threadIdx.y;
    b[y * n + x] = a[y * n + x];
}

__global__ void transposeNaive(const float* a, float* b, int n)
{
    int x = blockIdx.x * TILE + threadIdx.x, y = blockIdx.y * TILE + threadIdx.y;
    b[x * n + y] = a[y * n + x];                 // reads along a row, writes down a column
}

template <int PAD>
__global__ void transposeTiled(const float* a, float* b, int n)
{
    __shared__ float tile[TILE][TILE + PAD];
    int x = blockIdx.x * TILE + threadIdx.x, y = blockIdx.y * TILE + threadIdx.y;
    tile[threadIdx.y][threadIdx.x] = a[y * n + x];
    __syncthreads();
    x = blockIdx.y * TILE + threadIdx.x;         // the block's tile, written to its mirror place
    y = blockIdx.x * TILE + threadIdx.y;
    b[y * n + x] = tile[threadIdx.x][threadIdx.y];   // a column of the tile: 32 rows apart
}

// ---- 7. Launches: an empty kernel, and SAXPY on a little data ---------------------------
__global__ void nothing() {}

// ---- 8. Arithmetic: float against double ------------------------------------------------
template <class R>
__global__ void poly(R* x, int n)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i >= n) return;
    R a = x[i], s = 0;
    for (int k = 0; k < 256; ++k) s = s * a + R(0.999);   // one multiply-add a step
    x[i] = s;
}

// ---- 9. Integer division in the index ---------------------------------------------------
__global__ void rowcolDiv(const float* in, float* out, int n, int w)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) out[i] = in[i] + float(i / w) + float(i % w);
}

__global__ void rowcolShift(const float* in, float* out, int n, int lw)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) out[i] = in[i] + float(i >> lw) + float(i & ((1 << lw) - 1));
}

// ---- 10. Atomics: one histogram of 64 bins, global or private, spread or on one bin -------
#define BINS 64
__global__ void histAtomic(const int* bin, int n, unsigned* h)
{
    for (int i = blockIdx.x * blockDim.x + threadIdx.x; i < n; i += blockDim.x * gridDim.x)
        atomicAdd(&h[bin[i]], 1u);
}

__global__ void histPrivate(const int* bin, int n, unsigned* h)
{
    __shared__ unsigned mine[BINS];
    for (int b = threadIdx.x; b < BINS; b += blockDim.x) mine[b] = 0;
    __syncthreads();
    for (int i = blockIdx.x * blockDim.x + threadIdx.x; i < n; i += blockDim.x * gridDim.x)
        atomicAdd(&mine[bin[i]], 1u);
    __syncthreads();
    for (int b = threadIdx.x; b < BINS; b += blockDim.x) atomicAdd(&h[b], mine[b]);
}

// ------------------------------------------------------------------------------------------
static float* dev(size_t count, float value)
{
    float* p;
    CHECK(cudaMalloc(&p, count * sizeof(float)));
    std::vector<float> h(std::min(count, size_t(1) << 24), value);
    for (size_t at = 0; at < count; at += h.size())
        CHECK(cudaMemcpy(p + at, h.data(), std::min(h.size(), count - at) * sizeof(float),
                         cudaMemcpyHostToDevice));
    return p;
}

static void coalescing()
{
    std::printf("1. a warp's reads: out[i] = in[i * stride], n = 2^22, 256 threads a block\n");
    const int n = 1 << 22, th = 256, bl = n / th;
    float* in = dev(size_t(n) * 32, 1.0f);
    float* out = dev(n, 0.0f);
    for (int s : {1, 2, 4, 8, 16, 32}) {
        char name[64];
        std::snprintf(name, sizeof name, "stride %2d", s);
        timeit(name, 8.0 * n, [&] { gather<<<bl, th>>>(in, out, n, s); });
    }
    timeit("scattered (a permutation)", 8.0 * n, [&] { scatter<<<bl, th>>>(in, out, n); });
    CHECK(cudaFree(in)); CHECK(cudaFree(out));
}

static void layout()
{
    std::printf("2. p.x += p.vx * dt on 2^22 particles of 32 bytes\n");
    const int n = 1 << 22, th = 256, bl = n / th;
    std::vector<Particle> hp(n);
    for (int i = 0; i < n; ++i) hp[i] = {float(i % 100), 0, 0, 1.0f, 0, 0, 1, 0};
    Particle* p;
    CHECK(cudaMalloc(&p, n * sizeof(Particle)));
    CHECK(cudaMemcpy(p, hp.data(), n * sizeof(Particle), cudaMemcpyHostToDevice));
    float* x = dev(n, 0.0f);
    float* vx = dev(n, 1.0f);
    timeit("array of structures", 12.0 * n, [&] { moveAos<<<bl, th>>>(p, n, 0.001f); });
    timeit("structure of arrays", 12.0 * n, [&] { moveSoa<<<bl, th>>>(x, vx, n, 0.001f); });
    CHECK(cudaFree(p)); CHECK(cudaFree(x)); CHECK(cudaFree(vx));
}

static void product()
{
    const int n = 1024;
    std::printf("3. C = A B, n = %d, 16 x 16 blocks; GFLOP/s = 2 n^3 / time\n", n);
    std::vector<float> ha(n * n), hb(n * n), ref(n * n), got(n * n);
    for (int i = 0; i < n * n; ++i) { ha[i] = std::sin(0.01f * i); hb[i] = std::cos(0.013f * i); }
    float *A, *B, *C;
    CHECK(cudaMalloc(&A, n * n * 4)); CHECK(cudaMalloc(&B, n * n * 4)); CHECK(cudaMalloc(&C, n * n * 4));
    CHECK(cudaMemcpy(A, ha.data(), n * n * 4, cudaMemcpyHostToDevice));
    CHECK(cudaMemcpy(B, hb.data(), n * n * 4, cudaMemcpyHostToDevice));
    dim3 block(16, 16), grid(n / 16, n / 16);
    double flop = 2.0 * n * n * n;
    auto report = [&](const char* name, float ms) {
        CHECK(cudaMemcpy(got.data(), C, n * n * 4, cudaMemcpyDeviceToHost));
        double worst = 0;
        for (int i = 0; i < n * n; ++i) worst = std::max(worst, double(std::fabs(got[i] - ref[i]) / (std::fabs(ref[i]) + 1)));
        std::printf("  %-30s %8.1f GFLOP/s, largest difference from the plain kernel %.2g\n", name, flop / ms / 1e6, worst);
    };
    float ms = timeit("plain, x along the column", 0, [&] { matmul<<<grid, block>>>(A, B, C, n); });
    CHECK(cudaMemcpy(ref.data(), C, n * n * 4, cudaMemcpyDeviceToHost));
    report("plain, x along the column", ms);
    ms = timeit("plain, x along the row", 0, [&] { matmulSwapped<<<grid, block>>>(A, B, C, n); });
    report("plain, x along the row", ms);
    ms = timeit("tiled, T = 16", 0, [&] { matmulTiled<<<grid, block>>>(A, B, C, n); });
    report("tiled, T = 16", ms);
    cublasHandle_t h;
    cublasCreate(&h);
    const float one = 1.0f, zero = 0.0f;
    // cuBLAS is column-major: C^T = B^T A^T, so pass B first to get the row-major C = A B.
    ms = timeit("cublasSgemm", 0, [&] {
        cublasSgemm(h, CUBLAS_OP_N, CUBLAS_OP_N, n, n, n, &one, B, n, A, n, &zero, C, n);
    });
    report("cublasSgemm", ms);
    cublasDestroy(h);
    std::printf("  occupancy API, blocks of 256 an SM: plain %d, tiled %d\n",
                occupancy((const void*)matmul, 256, 0), occupancy((const void*)matmulTiled, 256, 0));
    CHECK(cudaFree(A)); CHECK(cudaFree(B)); CHECK(cudaFree(C));
}

static void occupancySweep()
{
    const int n = 1 << 24;
    std::printf("4. saxpy, n = 2^24, 12 bytes an element\n");
    float* x = dev(n, 1.0f);
    float* y = dev(n, 2.0f);
    for (int th : {32, 64, 128, 256, 512, 1024}) {
        char name[64];
        int b = occupancy((const void*)saxpy, th, 0);
        std::snprintf(name, sizeof name, "%4d threads, %2d blocks/SM", th, b);
        timeit(name, 12.0 * n, [&] { saxpy<<<(n + th - 1) / th, th>>>(n, 2.0f, x, y); });
    }
    CHECK(cudaFuncSetAttribute(saxpyHeld, cudaFuncAttributeMaxDynamicSharedMemorySize, 96 * 1024));
    CHECK(cudaFuncSetAttribute(saxpyHeld, cudaFuncAttributePreferredSharedMemoryCarveout, 100));
    for (int kb : {0, 24, 32, 48, 96}) {
        char name[64];
        size_t smem = size_t(kb) * 1024;
        int b = occupancy((const void*)saxpyHeld, 256, smem);
        std::snprintf(name, sizeof name, "256 thr, %2d KB held, %d blk/SM", kb, b);
        timeit(name, 12.0 * n, [&] { saxpyHeld<<<n / 256, 256, smem>>>(n, 2.0f, x, y); });
    }
    CHECK(cudaFree(x)); CHECK(cudaFree(y));
}

static void divergence()
{
    const int n = 1 << 22, th = 256, bl = n / th;
    std::printf("5. a branch on the data, n = 2^22, half the elements on each side\n");
    std::vector<float> sorted(n), mixed(n), low(n, 0.25f), high(n, 0.75f);
    for (int i = 0; i < n; ++i) {
        sorted[i] = i < n / 2 ? 0.25f : 0.75f;
        mixed[i] = (i % 2) ? 0.75f : 0.25f;
    }
    float *x, *y;
    CHECK(cudaMalloc(&x, n * 4)); CHECK(cudaMalloc(&y, n * 4));
    for (auto [name, data] : {std::pair<const char*, std::vector<float>*>{"all below t: sqrtf loop", &low},
                              {"all above t: a * a loop", &high},
                              {"sorted: warps agree", &sorted},
                              {"interleaved: warps split", &mixed}}) {
        CHECK(cudaMemcpy(x, data->data(), n * 4, cudaMemcpyHostToDevice));
        timeit(name, 0, [&] { branchy<<<bl, th>>>(x, y, n, 0.5f); });
    }
    CHECK(cudaFree(x)); CHECK(cudaFree(y));
}

static void transpose()
{
    const int n = 4096;
    std::printf("6. transpose of a %d x %d float matrix, 32 x 32 blocks\n", n, n);
    std::vector<float> h(size_t(n) * n), got(size_t(n) * n);
    for (size_t i = 0; i < h.size(); ++i) h[i] = float(i % 9973);
    float *a, *b;
    CHECK(cudaMalloc(&a, h.size() * 4)); CHECK(cudaMalloc(&b, h.size() * 4));
    CHECK(cudaMemcpy(a, h.data(), h.size() * 4, cudaMemcpyHostToDevice));
    dim3 block(TILE, TILE), grid(n / TILE, n / TILE);
    double bytes = 8.0 * n * n;
    auto check = [&](const char* name) {
        CHECK(cudaMemcpy(got.data(), b, h.size() * 4, cudaMemcpyDeviceToHost));
        long wrong = 0;
        for (int r = 0; r < n; ++r)
            for (int c = 0; c < n; ++c) wrong += got[size_t(c) * n + r] != h[size_t(r) * n + c];
        std::printf("  %-30s %ld elements wrong\n", name, wrong);
    };
    timeit("copy (no transpose)", bytes, [&] { copy2d<<<grid, block>>>(a, b, n); });
    timeit("naive", bytes, [&] { transposeNaive<<<grid, block>>>(a, b, n); });
    check("naive");
    timeit("tiled [32][32]", bytes, [&] { transposeTiled<0><<<grid, block>>>(a, b, n); });
    check("tiled [32][32]");
    timeit("tiled [32][33]", bytes, [&] { transposeTiled<1><<<grid, block>>>(a, b, n); });
    check("tiled [32][33]");
    CHECK(cudaFree(a)); CHECK(cudaFree(b));
}

static void launches()
{
    std::printf("7. 1000 launches in a row (the time is for all 1000)\n");
    const int big = 1000000;
    float* x = dev(big, 1.0f);
    float* y = dev(big, 2.0f);
    timeit("empty kernel x 1000", 0, [&] { for (int k = 0; k < 1000; ++k) nothing<<<1, 32>>>(); });
    timeit("saxpy n = 1000, x 1000", 0, [&] {
        for (int k = 0; k < 1000; ++k) saxpy<<<4, 256>>>(1000, 2.0f, x + 1000 * k, y + 1000 * k);
    });
    timeit("saxpy n = 10^6, once", 12.0 * big, [&] { saxpy<<<(big + 255) / 256, 256>>>(big, 2.0f, x, y); });
    CHECK(cudaFree(x)); CHECK(cudaFree(y));
}

static void precision()
{
    const int n = 1 << 22, th = 256, bl = n / th;
    std::printf("8. 256 multiply-adds an element, n = 2^22; GFLOP/s = 2 x 256 x n / time\n");
    float* xf = dev(n, 0.5f);
    double* xd;
    CHECK(cudaMalloc(&xd, n * sizeof(double)));
    CHECK(cudaMemset(xd, 0, n * sizeof(double)));
    double flop = 2.0 * 256 * n;
    float ms = timeit("float", 0, [&] { poly<float><<<bl, th>>>(xf, n); });
    std::printf("  %-30s %8.1f GFLOP/s\n", "float", flop / ms / 1e6);
    ms = timeit("double", 0, [&] { poly<double><<<bl, th>>>(xd, n); });
    std::printf("  %-30s %8.1f GFLOP/s\n", "double", flop / ms / 1e6);
    CHECK(cudaFree(xf)); CHECK(cudaFree(xd));
}

static void division()
{
    const int n = 1 << 24, th = 256, bl = n / th;
    std::printf("9. row and column from the index, n = 2^24, 8 bytes an element\n");
    float* in = dev(n, 1.0f);
    float* out = dev(n, 0.0f);
    timeit("i / w and i % w, w = 1000", 8.0 * n, [&] { rowcolDiv<<<bl, th>>>(in, out, n, 1000); });
    timeit("i / w and i % w, w = 1024", 8.0 * n, [&] { rowcolDiv<<<bl, th>>>(in, out, n, 1024); });
    timeit("i >> 10 and i & 1023", 8.0 * n, [&] { rowcolShift<<<bl, th>>>(in, out, n, 10); });
    CHECK(cudaFree(in)); CHECK(cudaFree(out));
}

static void atomics()
{
    const int n = 1 << 22;
    std::printf("10. a histogram of 64 bins, n = 2^22, 64 blocks of 256\n");
    std::vector<int> spread(n), one(n, 0);
    unsigned s = 12345;
    for (int i = 0; i < n; ++i) { s = s * 1664525u + 1013904223u; spread[i] = (s >> 16) % BINS; }
    int* bin;
    unsigned* h;
    CHECK(cudaMalloc(&bin, n * 4)); CHECK(cudaMalloc(&h, BINS * 4));
    for (auto [name, data] : {std::pair<const char*, std::vector<int>*>{"spread", &spread}, {"one bin", &one}}) {
        CHECK(cudaMemcpy(bin, data->data(), n * 4, cudaMemcpyHostToDevice));
        char label[64];
        std::snprintf(label, sizeof label, "global atomics, %s", name);
        timeit(label, 0, [&] { cudaMemset(h, 0, BINS * 4); histAtomic<<<64, 256>>>(bin, n, h); });
        std::snprintf(label, sizeof label, "private counts, %s", name);
        timeit(label, 0, [&] { cudaMemset(h, 0, BINS * 4); histPrivate<<<64, 256>>>(bin, n, h); });
        std::vector<unsigned> got(BINS);
        CHECK(cudaMemcpy(got.data(), h, BINS * 4, cudaMemcpyDeviceToHost));
        long total = 0;
        for (unsigned c : got) total += c;
        std::printf("  counted %ld of %d\n", total, n);
    }
    CHECK(cudaFree(bin)); CHECK(cudaFree(h));
}

int main(int argc, char** argv)
{
    CHECK(cudaEventCreate(&t0));
    CHECK(cudaEventCreate(&t1));
    int clock, width, sms;
    CHECK(cudaDeviceGetAttribute(&clock, cudaDevAttrMemoryClockRate, 0));
    CHECK(cudaDeviceGetAttribute(&width, cudaDevAttrGlobalMemoryBusWidth, 0));
    CHECK(cudaDeviceGetAttribute(&sms, cudaDevAttrMultiProcessorCount, 0));
    std::printf("memory clock %d kHz, bus %d bits, %d SMs; 2 x clock x width / 8 = %.1f GB/s\n",
                clock, width, sms, 2.0 * clock * 1e3 * width / 8 / 1e9);
    const char* only = argc > 1 ? argv[1] : "";
    auto want = [&](const char* part) { return !*only || std::strcmp(only, part) == 0; };
    if (want("coal")) coalescing();
    if (want("layout")) layout();
    if (want("product")) product();
    if (want("occ")) occupancySweep();
    if (want("div")) divergence();
    if (want("transpose")) transpose();
    if (want("launch")) launches();
    if (want("prec")) precision();
    if (want("intdiv")) division();
    if (want("atomics")) atomics();
    std::printf("%s\n", cudaGetErrorString(cudaGetLastError()));
    return 0;
}"###;

/// Part 1 of `slow.cu`.
const GATHER_CU: &str = r###"__global__ void gather(const float* in, float* out, int n, int stride)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) out[i] = in[size_t(i) * stride];
}

__global__ void scatter(const float* in, float* out, int n)     // n a power of two
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    unsigned j = (unsigned(i) * 2654435761u) & unsigned(n - 1);  // a permutation of 0..n-1
    if (i < n) out[i] = in[j];
}"###;

/// Part 2 of `slow.cu`.
const LAYOUT_CU: &str = r###"struct __align__(32) Particle { float x, y, z, vx, vy, vz, m, q; };   // 32 bytes

__global__ void moveAos(Particle* p, int n, float dt)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) p[i].x += p[i].vx * dt;
}

__global__ void moveSoa(float* x, const float* vx, int n, float dt)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) x[i] += vx[i] * dt;
}"###;

/// Part 5 of `slow.cu`.
const BRANCHY_CU: &str = r###"__global__ void branchy(const float* x, float* y, int n, float t)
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
}"###;

/// Part 6 of `slow.cu`.
const TRANSPOSE_CU: &str = r###"#define TILE 32
__global__ void copy2d(const float* a, float* b, int n)
{
    int x = blockIdx.x * TILE + threadIdx.x, y = blockIdx.y * TILE + threadIdx.y;
    b[y * n + x] = a[y * n + x];
}

__global__ void transposeNaive(const float* a, float* b, int n)
{
    int x = blockIdx.x * TILE + threadIdx.x, y = blockIdx.y * TILE + threadIdx.y;
    b[x * n + y] = a[y * n + x];                 // reads along a row, writes down a column
}

template <int PAD>
__global__ void transposeTiled(const float* a, float* b, int n)
{
    __shared__ float tile[TILE][TILE + PAD];
    int x = blockIdx.x * TILE + threadIdx.x, y = blockIdx.y * TILE + threadIdx.y;
    tile[threadIdx.y][threadIdx.x] = a[y * n + x];
    __syncthreads();
    x = blockIdx.y * TILE + threadIdx.x;         // the block's tile, written to its mirror place
    y = blockIdx.x * TILE + threadIdx.y;
    b[y * n + x] = tile[threadIdx.x][threadIdx.y];   // a column of the tile: 32 rows apart
}"###;

/// `tiny.py`, as run on laptopone.
const TINY_PY: &str = r###"# tiny.py: the same additions as 1000 small launches from Python, or one large one.
import statistics, time
import torch

def timed(f, reps=7):
    f()                                    # a first run, not timed
    torch.cuda.synchronize()
    ts = []
    for _ in range(reps):
        t0 = time.perf_counter()
        f()
        torch.cuda.synchronize()           # wait for the GPU before reading the clock
        ts.append((time.perf_counter() - t0) * 1e3)
    return statistics.median(ts), min(ts), max(ts)

small = [torch.ones(1000, device="cuda") for _ in range(1000)]
x_small = torch.ones(1000, device="cuda")
big = torch.ones(1000 * 1000, device="cuda")
x_big = torch.ones(1000 * 1000, device="cuda")

def loop():
    for y in small:
        y.add_(x_small, alpha=2.0)         # one kernel launch each

def once():
    big.add_(x_big, alpha=2.0)             # one launch for all 10^6

print(torch.__version__, torch.cuda.get_device_name(0))
for name, f in [("1000 x add_ on 1000", loop), ("1 x add_ on 10^6", once)]:
    med, lo, hi = timed(f)
    print(f"{name:22s} {med:8.3f} ms (min {lo:.3f}, max {hi:.3f})")"###;

/// The two rules of `slowcpu.rs`, as run on the server.
const SECTORS_RS: &str = r###"/// The distinct 32-byte sectors a warp's 32 byte addresses touch.
fn sectors(addrs: &[u64]) -> usize {
    addrs.iter().map(|a| a / 32).collect::<BTreeSet<_>>().len()
}

/// Resident blocks an SM of compute capability 8.6 holds, and the limit that binds:
/// 16 blocks, 48 warps, 65 536 registers rounded to 256 a warp, 100 KB shared + 1 KB a block.
fn occupancy(threads: u32, regs: u32, smem: u32) -> (u32, u32, &'static str) {
    let warps = threads.div_ceil(32);
    let by_blocks = 16;
    let by_warps = 48 / warps;
    let per_warp = (regs * 32).div_ceil(256) * 256;
    let by_regs = (65_536 / per_warp) / 4 * 4 / warps;
    let by_smem = if smem == 0 { u32::MAX } else { 100 * 1024 / (smem + 1024) };
    let mut best = (by_blocks, "blocks");
    for (n, why) in [(by_warps, "warps"), (by_regs, "registers"), (by_smem, "shared memory")] {
        if n < best.0 {
            best = (n, why);
        }
    }
    (best.0, best.0 * warps, best.1)
}"###;

/// The first line `slow.cu` printed on laptopone (the second of three runs, as every part below).
const RUN_HEAD: &str =
    r###"memory clock 6001000 kHz, bus 128 bits, 20 SMs; 2 x clock x width / 8 = 192.0 GB/s"###;

/// Part 1 of the run.
const RUN_COAL: &str = r###"1. a warp's reads: out[i] = in[i * stride], n = 2^22, 256 threads a block
  stride  1                         0.186 ms (min 0.185, max 0.187)   180.1 GB/s
  stride  2                         0.280 ms (min 0.279, max 0.281)   120.0 GB/s
  stride  4                         0.456 ms (min 0.455, max 0.458)    73.6 GB/s
  stride  8                         0.817 ms (min 0.817, max 0.818)    41.1 GB/s
  stride 16                         0.817 ms (min 0.816, max 0.818)    41.1 GB/s
  stride 32                         0.817 ms (min 0.816, max 0.817)    41.1 GB/s
  scattered (a permutation)         1.562 ms (min 1.558, max 1.566)    21.5 GB/s"###;

/// Part 2 of the run.
const RUN_LAYOUT: &str = r###"2. p.x += p.vx * dt on 2^22 particles of 32 bytes
  array of structures               1.496 ms (min 1.493, max 1.498)    33.6 GB/s
  structure of arrays               0.281 ms (min 0.279, max 0.284)   179.4 GB/s"###;

/// Part 3 of the run.
const RUN_PRODUCT: &str = r###"3. C = A B, n = 1024, 16 x 16 blocks; GFLOP/s = 2 n^3 / time
  plain, x along the column         3.529 ms (min 3.524, max 3.533)
  plain, x along the column         608.6 GFLOP/s, largest difference from the plain kernel 0
  plain, x along the row           15.583 ms (min 15.350, max 16.927)
  plain, x along the row            137.8 GFLOP/s, largest difference from the plain kernel 0
  tiled, T = 16                     2.833 ms (min 2.726, max 2.835)
  tiled, T = 16                     757.9 GFLOP/s, largest difference from the plain kernel 0
  cublasSgemm                       0.403 ms (min 0.402, max 0.411)
  cublasSgemm                      5322.7 GFLOP/s, largest difference from the plain kernel 4e-06
  occupancy API, blocks of 256 an SM: plain 6, tiled 6"###;

/// Part 4 of the run.
const RUN_OCC: &str = r###"4. saxpy, n = 2^24, 12 bytes an element
    32 threads, 16 blocks/SM        1.161 ms (min 1.160, max 1.163)   173.4 GB/s
    64 threads, 16 blocks/SM        1.096 ms (min 1.094, max 1.098)   183.7 GB/s
   128 threads, 12 blocks/SM        1.102 ms (min 1.097, max 1.111)   182.7 GB/s
   256 threads,  6 blocks/SM        1.106 ms (min 1.102, max 1.107)   182.0 GB/s
   512 threads,  3 blocks/SM        1.098 ms (min 1.095, max 1.106)   183.4 GB/s
  1024 threads,  1 blocks/SM        1.106 ms (min 1.106, max 1.106)   182.0 GB/s
  256 thr,  0 KB held, 6 blk/SM     1.104 ms (min 1.099, max 1.108)   182.4 GB/s
  256 thr, 24 KB held, 4 blk/SM     1.090 ms (min 1.089, max 1.091)   184.8 GB/s
  256 thr, 32 KB held, 3 blk/SM     1.116 ms (min 1.115, max 1.117)   180.4 GB/s
  256 thr, 48 KB held, 2 blk/SM     1.170 ms (min 1.169, max 1.172)   172.0 GB/s
  256 thr, 96 KB held, 1 blk/SM     1.785 ms (min 1.784, max 1.786)   112.8 GB/s"###;

/// Part 5 of the run.
const RUN_DIV: &str = r###"5. a branch on the data, n = 2^22, half the elements on each side
  all below t: sqrtf loop           0.658 ms (min 0.657, max 0.658)
  all above t: a * a loop           0.193 ms (min 0.191, max 0.194)
  sorted: warps agree               0.424 ms (min 0.423, max 0.425)
  interleaved: warps split          0.759 ms (min 0.758, max 0.760)"###;

/// Part 6 of the run.
const RUN_TRANS: &str = r###"6. transpose of a 4096 x 4096 float matrix, 32 x 32 blocks
  copy (no transpose)               0.784 ms (min 0.783, max 0.785)   171.2 GB/s
  naive                             2.019 ms (min 2.018, max 2.020)    66.5 GB/s
  naive                          0 elements wrong
  tiled [32][32]                    1.088 ms (min 1.080, max 1.103)   123.3 GB/s
  tiled [32][32]                 0 elements wrong
  tiled [32][33]                    0.814 ms (min 0.814, max 0.816)   164.9 GB/s
  tiled [32][33]                 0 elements wrong"###;

/// Part 7 of the run.
const RUN_LAUNCH: &str = r###"7. 1000 launches in a row (the time is for all 1000)
  empty kernel x 1000               1.979 ms (min 1.962, max 2.020)
  saxpy n = 1000, x 1000            2.054 ms (min 2.052, max 2.059)
  saxpy n = 10^6, once              0.070 ms (min 0.069, max 0.071)   172.3 GB/s"###;

/// Part 8 of the run.
const RUN_PREC: &str = r###"8. 256 multiply-adds an element, n = 2^22; GFLOP/s = 2 x 256 x n / time
  float                             0.269 ms (min 0.267, max 0.270)
  float                            7979.7 GFLOP/s
  double                           16.275 ms (min 16.274, max 16.276)
  double                            131.9 GFLOP/s"###;

/// Part 9 of the run.
const RUN_INTDIV: &str = r###"9. row and column from the index, n = 2^24, 8 bytes an element
  i / w and i % w, w = 1000         0.737 ms (min 0.736, max 0.738)   182.1 GB/s
  i / w and i % w, w = 1024         0.737 ms (min 0.736, max 0.740)   182.0 GB/s
  i >> 10 and i & 1023              0.737 ms (min 0.735, max 0.738)   182.0 GB/s"###;

/// Part 10 of the run.
const RUN_ATOM: &str = r###"10. a histogram of 64 bins, n = 2^22, 64 blocks of 256
  global atomics, spread            1.231 ms (min 1.231, max 1.232)
  private counts, spread            0.102 ms (min 0.101, max 0.103)
  counted 4194304 of 4194304
  global atomics, one bin           2.295 ms (min 2.295, max 2.296)
  private counts, one bin           0.102 ms (min 0.101, max 0.105)
  counted 4194304 of 4194304"###;

/// `tiny.py` on laptopone, the first of three runs.
const RUN_TINY: &str = r###"2.15.0+cu132 NVIDIA GeForce RTX 3050 Ti Laptop GPU
1000 x add_ on 1000       4.782 ms (min 4.765, max 4.832)
1 x add_ on 10^6          0.080 ms (min 0.078, max 0.081)"###;

/// `nvcc -arch=sm_86 --resource-usage` on `slow.cu`, on laptopone: the lines of the kernels the text uses.
const RES_RUN: &str = r###"ptxas info    : Compiling entry function '_Z6gatherPKfPfii' for 'sm_86'
ptxas info    : Used 10 registers, used 0 barriers, 376 bytes cmem[0]
ptxas info    : Compiling entry function '_Z7moveAosP8Particleif' for 'sm_86'
ptxas info    : Used 8 registers, used 0 barriers, 368 bytes cmem[0]
ptxas info    : Compiling entry function '_Z6matmulPKfS0_Pfi' for 'sm_86'
ptxas info    : Used 40 registers, used 0 barriers, 380 bytes cmem[0]
ptxas info    : Compiling entry function '_Z11matmulTiledPKfS0_Pfi' for 'sm_86'
ptxas info    : Used 36 registers, used 1 barriers, 2048 bytes smem, 380 bytes cmem[0]
ptxas info    : Compiling entry function '_Z5saxpyifPKfPf' for 'sm_86'
ptxas info    : Used 10 registers, used 0 barriers, 376 bytes cmem[0]
ptxas info    : Compiling entry function '_Z9saxpyHeldifPKfPf' for 'sm_86'
ptxas info    : Used 12 registers, used 0 barriers, 376 bytes cmem[0]
ptxas info    : Compiling entry function '_Z14transposeTiledILi0EEvPKfPfi' for 'sm_86'
ptxas info    : Used 14 registers, used 1 barriers, 4096 bytes smem, 372 bytes cmem[0]"###;

/// `slowcpu.rs` on the server: the sectors of the product and the transpose.
const CPU_MATMUL: &str = r###"  matmul, one k: x along the column reads A 2 + B 2 sectors; x along the row A 16 + B 1
  transpose, a warp of 32 x: reads 4 sectors, naive writes 32
  tile column read: 1 banks with [32][32], 32 with [32][33]"###;

/// `slowcpu.rs` on the server: the occupancy by hand.
const CPU_OCC: &str = r###"occupancy on 8.6 by hand (threads, registers, shared bytes):
  saxpy 32          16 blocks, 16 warps,  33.3%, bound by blocks
  saxpy 64          16 blocks, 32 warps,  66.7%, bound by blocks
  saxpy 128         12 blocks, 48 warps, 100.0%, bound by warps
  saxpy 256          6 blocks, 48 warps, 100.0%, bound by warps
  saxpy 512          3 blocks, 48 warps, 100.0%, bound by warps
  saxpy 1024         1 blocks, 32 warps,  66.7%, bound by warps
  held 24 KB         4 blocks, 32 warps,  66.7%, bound by shared memory
  held 32 KB         3 blocks, 24 warps,  50.0%, bound by shared memory
  held 48 KB         2 blocks, 16 warps,  33.3%, bound by shared memory
  held 96 KB         1 blocks,  8 warps,  16.7%, bound by shared memory
  matmul 256         6 blocks, 48 warps, 100.0%, bound by warps
  matmulTiled 256    6 blocks, 48 warps, 100.0%, bound by warps
  transpose 1024     1 blocks, 32 warps,  66.7%, bound by warps
  48 registers       5 blocks, 40 warps,  83.3%, bound by registers
  64 registers       4 blocks, 32 warps,  66.7%, bound by registers
  BPG 37 regs, 128  12 blocks, 48 warps, 100.0%, bound by warps
  BPG 37 regs, 320   4 blocks, 40 warps,  83.3%, bound by warps"###;

/// The bandwidth of laptopone by the Best Practices Guide's formula (9.2.1)
/// from what the device reports: 2 × 6 001 000 kHz × 128 bits ÷ 8, in GB/s.
const LAPTOP_BW: f64 = 192.0;
/// The model's FP32 peak of laptopone: 2 560 CUDA cores (NVIDIA's page) ×
/// 2 FLOP a multiply-add × 1.695 GHz (the top of its boost range), rounded
/// to the figure's step of 10 GFLOP/s.
const LAPTOP_PEAK: f64 = 8680.0;
/// The SAXPY of the bound question: n = 2^24.
const SAXPY_N: f64 = 16_777_216.0;
/// The occupancy question: threads a block and registers a thread.
const OQ: (u32, u32) = (128, 56);

#[allow(clippy::too_many_lines)]
fn slow() -> Lesson {
    let stride3 = Warp {
        pattern: 2,
        k: 3,
        offset: 0,
    }
    .sectors()
    .len();
    let (oq_blocks, oq_warps, _) = limits(OQ.0, OQ.1, 0);
    let bound_ms = 12.0 * SAXPY_N / LAPTOP_BW / 1e6;
    let predicted = |s: f64| 180.0 * 8.0 / (4.0 * s.min(8.0) + 4.0);
    Lesson::new("gpus", "slow", "Coalescing, occupancy and other reasons a kernel is slow", 30)
    .summary("Count the memory sectors a warp's loads touch and fix the layout that wastes them, work out occupancy from a kernel's threads, registers and shared memory and say when it matters, bound a kernel by bandwidth or arithmetic, and name the cause of a slow kernel from its numbers, each against measurements on laptopone.")
    .text(
        r#"
**Right, and still slow.** *Writing and launching a kernel* ended with kernels that give the right answer, timed with events: SAXPY over 2²⁴ floats in about 1.1 ms. This lesson is about the distance between a right kernel and a fast one. Its causes, in the order they usually cost most: how a warp's threads reach global memory, how many warps an SM keeps busy, branches and bank conflicts, too little work for a launch, and the roof that no kernel passes, the memory's bandwidth.

Every cause here comes with a pair of kernels that do the same work in a fast and a slow way, written for this lesson as `slow.cu` and run on laptopone (RTX 3050 Ti Laptop GPU, CUDA 13.2 Update 2, mains power, nothing else on the GPU, no compile running). Each line of its output is the median of nine runs timed with events after one warm-up run, with the fastest and slowest; the whole program ran three times, and where the three runs differ, the text says so. The rules come from two books of NVIDIA's CUDA 13.2 documentation, the Programming Guide and the Best Practices Guide, section by section. What a rule cannot explain, the lesson says plainly; *Profiling a GPU program*, next, measures inside the kernel what this lesson can only infer from its time.
"#,
    )
    .text(&format!(
        r#"
**Coalescing: what a warp's loads cost.** The Programming Guide v13.2, section 2.2.4.1, *Coalesced Global Memory Access*: "Global memory is accessed via 32-byte memory transactions." When the 32 threads of a warp execute a load, the warp "coalesces the memory requests from all the threads in that warp into the number of memory transactions necessary". The Best Practices Guide v13.2 (10.2.1) says the same for compute capability 6.0 and up, laptopone's 8.6 included: "the data access unit is 32-byte". This lesson calls each aligned 32 bytes a **sector**. So the cost of a warp's load is the number of different sectors its 32 addresses fall in:

- 32 threads reading 32 consecutive 4-byte words from an aligned start touch 4 sectors, 128 bytes, all of them used: "100% utilization of the memory system" (Programming Guide). Permuting the threads within those sectors changes nothing (Best Practices 10.2.1.1).
- The same 32 words starting one word late touch 5 sectors (10.2.1.2, *A Sequential but Misaligned Access Pattern*).
- A stride of 2 words: "A stride of 2 results in a 50% of load/store efficiency since half the elements in the transaction are not used" (10.2.1.4, *Strided Accesses*), and as the stride grows the efficiency falls "until the point where 32 32-byte segments are loaded for the 32 threads in a warp".
- The Programming Guide's worst case, threads "32 bytes or more apart": 32 sectors, 1 024 bytes moved for 128 used, "128 / 1024 = 12.5%".

The rule as a program: `slowcpu.rs`, run on this server, counts the sectors of 32 addresses; the occupancy part comes later in the lesson.

```rust
{SECTORS_RS}
```
"#
    ))
    .number(
        "sectors",
        "A warp reads `float`s at a stride of 3: lane l reads word 3l of an array that starts on a sector boundary. How many 32-byte sectors does the load touch?",
        stride3 as f64,
        "sectors",
        &format!(
            "{stride3}. The lanes read words 0, 3, 6, …, 93, bytes 0 to 375. A sector holds 8 words, and the words read run from sector 0 to sector ⌊93 ÷ 8⌋ = 11 with no sector skipped: a stride of 3 is less than 8, so every sector in that range has a word in it. 12 sectors, 384 bytes moved for 128 used: {}.\n\nThe tempting answer is 11, from ⌊93 ÷ 8⌋ = 11 without counting sector 0 itself: the range from sector 0 to sector 11 is 12 sectors. From a stride of 8 words on, each lane has a sector of its own and the count stays at 32.",
            pct(128.0 / (32.0 * stride3 as f64)),
        ),
    )
    .hint("Find the last word the warp reads, 3 × 31, and the sector it falls in. Is any sector between the first and the last skipped?")
    .figure(
        fig("coal-warp"),
        "A model of one warp's load of 32 `float`s by the rule of the Programming Guide's section 2.2.4.1: a load costs one 32-byte sector for each different sector its addresses touch. Each row of 8 cells below the lanes is one sector the warp touches; a filled cell is a word a lane reads, an empty one is fetched and not used. Pick the layout: particles of k words in an array of structures (the warp reads field x of 32 particles), the same field as an array of its own (a structure of arrays), an array read at stride k, or a scatter over 16 MiB by a fixed permutation. The offset starts the array that many words past a sector boundary.",
    )
    .goal(
        "fewest",
        "The warp reads the x of 32 particles, each a structure of 8 floats. Change the layout, not the work, so that the load touches the fewest sectors a warp can.",
        fig("coal-warp"),
        "particles=1&sectors=4",
        "Pick the structure of arrays with no offset: the 32 x values are 32 consecutive words, 4 sectors, every byte used. In the array of structures each particle's x is 32 bytes from the next one's, so every lane needs a sector of its own: 32 sectors, 1 024 bytes moved for 128 used. A structure of one field is the same thing as the separate array, which is why k = 1 also gives 4.\n\nTry an offset of 1 with the structure of arrays: 5 sectors, the misaligned case of Best Practices 10.2.1.2; at an offset of 8 the array starts on a sector again and it is 4. The same section: \"Memory allocated through the CUDA Runtime API, such as via `cudaMalloc()`, is guaranteed to be aligned to at least 256 bytes\", so misalignment comes from offsets you add yourself, such as a slice that starts at element 1, and from block sizes that are not \"multiples of the warp size\".",
    )
    .hint("Each particle's x is 8 words from the next. Which layout puts the 32 x values next to each other?")
    .text(&format!(
        r#"
**What laptopone measured.** The first part of `slow.cu` copies 2²² floats, reading `in[i * stride]` and writing `out[i]`, and then reads the same input by a scatter, a fixed permutation of the indices:

```cpp
{GATHER_CU}
```

```
{RUN_HEAD}
{RUN_COAL}
```

The GB/s are useful bytes, 8 an element (4 read, 4 written), as the Best Practices Guide's effective bandwidth counts them (9.2.2). The sector rule predicts this column. The writes are coalesced at every stride; a read at stride s moves 4s bytes an element up to a stride of 8, and 32 from there on. If the memory delivers 180 GB/s of whatever it moves, the useful rate is 180 × 8 ÷ (4s + 4): {} GB/s at a stride of 2, {} at 4, {} from 8 on. Measured: 120.0, 73.6 and 41.1. And flat from 8 to 32, as the guide's "until the point where 32 32-byte segments are loaded" says it must be.

The scatter is where the rule fails. It too touches 32 sectors a warp (`slowcpu.rs` checked the worst of 1 024 warps), so the rule predicts the stride-8 time, and laptopone took about twice that: 1.56 to 1.60 ms in the three runs against 0.82. The sector count is not the whole cost of a scattered load; what else it pays is a question for the profiler in the next lesson, and this lesson does not guess.

**Structures on a GPU.** *Cache-friendly data* showed an array of structs on the CPU moving whole cache lines for one field, and the struct of arrays that fixes it. On a GPU it is the same lesson with the warp as the unit: one load of a field is a strided load, at a stride of the structure's size. Part 2 updates `p.x += p.vx * dt` for 2²² particles of 32 bytes, both ways:

```cpp
{LAYOUT_CU}
```

```
{RUN_LAYOUT}
```

5.3 times slower for the array of structures. By the rule, its load of `p[i].x` touches 32 sectors a warp, the load of `p[i].vx` the same 32 again (32 + 32 sectors, by the rule above), and the structure of arrays 4 + 4. If each particle's 32 bytes cross once to be read and once to be written back, it moves 64 bytes for 12 useful: 180 × 12 ÷ 64 = 33.75 GB/s, against the 33.6 measured. That fits; that it is the reason is for the profiler's sector counts to confirm.
"#,
        tidy(predicted(2.0), 1),
        tidy(predicted(4.0), 1),
        tidy(predicted(8.0), 1),
    ))
    .number(
        "aoswaste",
        "In the array of structures above (8 floats a particle, 32 bytes), `p.x += p.vx * dt` reads x and vx. What share of the bytes the warp's loads fetch is never used, in percent?",
        75.0,
        "%",
        "75%. Each lane's x and vx lie in its particle's 32-byte sector, so the two loads fetch 32 sectors, each serving 8 of its 32 bytes: 256 bytes used of 1 024 fetched, a quarter. The other three quarters, y, z, vy, vz, m and q, ride along.\n\nTwo tempting slips. 7 ÷ 8 = 87.5% counts only x, as if vx came from elsewhere; but vx is in the same sector, so the second load needs nothing new from memory if the first sector is still at hand. And 50% would be the share if a structure were 16 bytes. In the structure of arrays nothing is wasted, and on laptopone it ran at 179 GB/s of useful bytes against 33.6.",
    )
    .hint("Find what one lane's sector holds, and how many of its 32 bytes the two loads use.")
    .text(&format!(
        r#"
**Rows and columns: the matrix product.** In `matmul` of *Writing and launching a kernel*, x is the column: neighbouring lanes have neighbouring `col`. A warp of a 16 × 16 block is two rows of 16 lanes. At each step k it reads `A[row * n + k]`, two different words that each lane of a row shares, and `B[k * n + col]`, 16 consecutive words twice: 2 + 2 sectors. Swap the roles so that x walks down the rows (`matmulSwapped` in `slow.cu`) and the same step reads 16 rows of A, 16 sectors, and two columns of B in one sector: 17. `slowcpu.rs`:

```
{CPU_MATMUL}
```

On laptopone, n = 1 024, with the tiled kernel of *GPU memory: global, shared, registers* and cuBLAS beside them:

```
{RUN_PRODUCT}
```

The swapped kernel is about 4.4 times slower for the same arithmetic and, to the last bit, the same answer. The tiled kernel gained a little over the plain one, which already reads B in full sectors and finds much of A in the caches. (The plain kernel's median was 3.68, 3.53 and 3.55 ms in the three runs, and one run of the tiled kernel took 3.04 ms: here the spread is wider than elsewhere.)

**The transpose.** The Programming Guide's own example of a load that coalesces and a store that does not (2.2.4.1.1): read `a` along a row, write `b` down a column, consecutive threads "ld (leading dimension) elements apart". Its repair (2.2.4.2.1) stages a 32 × 32 tile in shared memory so that both the read and the write run along rows; the tile is then read down a column, which is the 32-way bank conflict of *GPU memory: global, shared, registers*, and the padded tile `[32][33]` removes it:

```cpp
{TRANSPOSE_CU}
```

```
{RUN_TRANS}
```

Each step is the rule of a lesson: the naive store touches 32 sectors a warp (66.5 GB/s); the tile makes the store 4 sectors and leaves 32 lanes on one bank (123 GB/s); the padding spreads them over 32 banks (165 GB/s), close to the plain copy's 171. Every version checked every element against the CPU.
"#
    ))
    .text(&format!(
        r#"
**Occupancy.** An SM hides the hundreds of cycles of a load by switching to another warp that is ready. So it needs warps. The Best Practices Guide v13.2 (11.1): "Occupancy is the ratio of the number of active warps per multiprocessor to the maximum number of possible active warps", and the Programming Guide (2.2.7) lists what limits it: resident blocks, resident threads, registers and shared memory an SM. For compute capability 8.6, from the Programming Guide's Tables 30 and 31 (5.1.3):

```
resident blocks an SM          16
resident warps an SM           48   (1 536 threads)
32-bit registers an SM         64 K (65 536), at most 255 a thread
shared memory an SM            100 KB, at most 99 KB a block
```

and CUDA reserves 1 KB of shared memory for each block (*GPU memory: global, shared, registers*). Registers are handed out by the warp: "register allocations are rounded up to the nearest 256 registers per warp" (Best Practices 11.1.1), and a block's are allocated all at once. So, with w warps a block:

```
blocks = min( 16,
              ⌊48 ÷ w⌋,
              ⌊⌊65 536 ÷ (⌈32 × registers ÷ 256⌉ × 256)⌋₄ ÷ w⌋,
              ⌊100 KB ÷ (shared a block + 1 KB)⌋ )
occupancy = blocks × w ÷ 48
```

Here ⌊…⌋₄ rounds the warps the registers allow down to a multiple of 4. The guide does not state that rounding; it is the one that reproduces both of the guide's examples below and every answer of the Runtime API on laptopone.

The guide's own example, on compute capability 7.0 (64 warps): blocks of 128 threads at 37 registers give 75%, 12 blocks, and blocks of 320 at the same 37 give 63%, because "only four 320-thread blocks can reside on a multiprocessor"; the formula with 7.0's limits gives both (without the rounding to 4 it would give five blocks of 320). On laptopone the Runtime API's `cudaOccupancyMaxActiveBlocksPerMultiprocessor(&blocks, kernel, threads, sharedBytes)` ("Returns occupancy for a device function") gave the formula's answer for every case tried: kernels capped with `__maxnreg__` (Programming Guide 5.4.3.3) at 32 to 64 registers, in blocks of 128, 256, 320 and 512 threads (`regs.cu`), and again in blocks of 96, 160, 192, 224, 288 and 352, where the rounding to 4 changes the answer (at 48 registers, 96 threads: 13 blocks, not 14; 192 threads: 6, not 7), and every kernel of `slow.cu`. Where the registers come from: `nvcc --resource-usage`, on laptopone:

```
{RES_RUN}
```

The formula as `slowcpu.rs` runs it, for those kernels:

```
{CPU_OCC}
```
"#
    ))
    .number(
        "occwarps",
        &format!(
            "A kernel runs in blocks of {} threads and uses {} registers a thread, with no shared memory. How many warps are active on an SM of compute capability 8.6?",
            OQ.0, OQ.1
        ),
        f64::from(oq_warps),
        "warps",
        &format!(
            "{oq_warps}, {}. A warp needs 32 × 56 = 1 792 registers, already a multiple of 256; a block of 4 warps 7 168; and 65 536 ÷ 7 168 = 9.1, so {oq_blocks} blocks, {oq_warps} warps. The other limits allow more: 16 blocks, and 48 ÷ 4 = 12 by warps. On laptopone the occupancy API gave 9 blocks of 128 for a kernel at exactly 56 registers.\n\nAt 48 registers it would be 10 blocks, 40 warps; at 64, 8 blocks, 32 warps; at 40 or fewer, 12 blocks and all 48 warps. The count moves in steps, so a register or two can cost a block, or nothing.",
            pct(f64::from(oq_warps) / 48.0),
        ),
    )
    .hint("Registers a block = 4 warps × 32 × 56. How many such blocks fit in 65 536?")
    .figure(
        fig("coal-occupancy"),
        "A model of one SM of compute capability 8.6 by the formula above: the limits of the Programming Guide's Tables 30 and 31, registers rounded up to 256 a warp (Best Practices 11.1.1), and 1 KB of shared memory reserved a block. Set the threads a block, the registers a thread and the shared memory a block. Each row is one limit and the blocks it allows; the row that allows fewest binds. The strip is the SM's 48 warp slots, filled by the resident blocks. It starts at 256 threads and 48 registers.",
    )
    .goal(
        "full",
        "Bring this kernel, 256 threads a block and 48 registers a thread, to full occupancy by changing one thing.",
        fig("coal-occupancy"),
        "warps=48&threads=256&smem=0",
        "Lower the registers to 40 or fewer. At 48 a block needs 8 × 1 536 = 12 288 registers and 5 blocks fit, 40 warps; at 40 a block needs 8 × 1 280 = 10 240 and 6 fit, 48 warps. Changing the block size does not get there: 128 threads at 48 registers is 10 blocks, 40 warps again, and 192 threads 6 blocks, 36.\n\nTwo ways to ask the compiler for 40: `-maxrregcount=40` for a file, or `__launch_bounds__` for one kernel (Best Practices 11.1, 11.1.1). The Programming Guide's warning (2.2.7): \"If the kernel needs more registers than this specified amount, the kernel is likely to spill to local memory\", which costs global memory's latency, though \"In some cases even though spilling occurs, limiting registers allows more thread blocks to be scheduled.\" Whether the trade pays is measured, not assumed.",
    )
    .hint("Watch which row binds. Only one of the three settings moves the register row.")
    .choice(
        "occpredict",
        "laptopone's SAXPY on 2²⁴ floats runs at full occupancy, 6 blocks of 256 an SM, in about 1.10 ms. Each block is now made to hold 48 KB of shared memory that it never uses, so only 2 blocks fit an SM: a third of the warps. What does the time do?",
        &[
            "About three times as long: a third of the warps does a third of the work at a time",
            "About 6% longer: a third of the warps still keeps the memory nearly as busy",
            "Nothing at all: SAXPY uses no shared memory",
            "The launch fails: 2 blocks of 48 KB exceed the 99 KB a block may have",
        ],
        1,
        "On laptopone it went from 1.10 ms to 1.17 ms, 6% longer. With 32 KB held (3 blocks, 50%) it was 1.12 ms, and with 24 KB (4 blocks, 67%) 1.09 ms, a little faster than full occupancy. Only at 96 KB, one block and 17%, did it collapse: 1.79 ms.\n\nThe first answer assumes the time is the warps' work; for SAXPY it is the memory's, and 16 warps an SM, each with a load outstanding, still keep it nearly busy. The held memory does cost something real, though: the guide's limit is 99 KB for one block, and 2 × 49 KB fit in 100. This is the guide's caution in a measurement: \"Higher occupancy does not always equate to higher performance\", while \"low occupancy always interferes with the ability to hide memory latency\" (Best Practices 11.1).",
    )
    .text(&format!(
        r#"
**What occupancy did on laptopone.** Part 4 of `slow.cu` runs one SAXPY over 2²⁴ floats in every block size, and then at 256 threads with shared memory requested at launch and never used (`saxpyHeld`, with `cudaFuncSetAttribute` raising the dynamic limit to 96 KB and the carveout to its largest), which lowers the occupancy and changes nothing else. The occupancy API's blocks an SM are in each line:

```
{RUN_OCC}
```

Every row agrees with the formula. From 64 threads up the time is flat within 1%, although blocks of 64 fill only 32 of 48 warp slots (16 blocks, the block limit) and blocks of 1 024 also 32 (one block an SM; two would need 64 warps). Blocks of 32 threads are 5% slower, and they too have 16 warps an SM, by the block limit: the same occupancy as 48 KB held, and the same time within 1%. The Best Practices Guide (11.3): "A minimum of 64 threads per block should be used, and only if there are multiple concurrent blocks per multiprocessor", "Between 128 and 256 threads per block is a good initial range for experimentation", and "improving occupancy from 66 percent to 100 percent generally does not translate to a similar increase in performance". On this GPU, for this kernel, the useful threshold was about a third.

**Divergence, banks and atomics, measured.** Three causes of earlier lessons, each as a pair. Divergence (*Threads, blocks, grids and the hardware under them*): `branchy` runs a loop of 64 squarings on one side of a branch and 64 square roots on the other, over 2²² floats, half on each side:

```cpp
{BRANCHY_CU}
```

```
{RUN_DIV}
```

Sorted, whole warps agree and the time is the mean of the two sides, 0.424 to 0.425 ms in the three runs against (0.658 + 0.193) ÷ 2 = 0.4255. Interleaved, every warp runs both sides, and the masking model of that lesson predicts their sum, 0.851 ms. laptopone took 0.76 to 0.80 ms in the three runs: 1.8 to 1.9 times the sorted time, and less than the sum. The model is right about the direction and the size, not to the last 10%; this lesson did not find out why.

Atomics (*Writing and launching a kernel*): the histogram of 64 bins over 2²² elements, in 64 blocks of 256:

```
{RUN_ATOM}
```

With global atomics, all elements in one bin took 1.9 times as long as spread data, the contention the Programming Guide warns of (2.2.5: "Atomic functions should be used sparingly as they enforce thread synchronization that can impact performance"); private counts in shared memory took 0.10 ms either way, 12 to 23 times faster.
"#
    ))
    .text(&format!(
        r#"
**The roof: bytes over bandwidth.** *The roofline: compute bound or memory bound* gave every loop a floor on its time: its bytes over the memory's bandwidth, or its operations over the peak, whichever is larger. A kernel cannot beat it whatever its threads do. For the bandwidth, the Best Practices Guide (9.2.1, *Theoretical Bandwidth Calculation*) multiplies the memory clock by the interface's width in bytes and by 2 "due to the double data rate"; its V100 example gives 898 GB/s. laptopone's device reports a memory clock of 6 001 000 kHz and a bus of 128 bits (`cudaDeviceGetAttribute`, first line of the output above): 2 × 6.001 × 10⁹ × 16 bytes = 192 GB/s. That is the guide's formula applied to what the device reports, not a figure NVIDIA's page gives (it gives none).

SAXPY moves 12 bytes an element, so on 2²⁴ elements its time is at least 12 × 2²⁴ ÷ 192 GB/s. It measured 1.09 to 1.11 ms, about 95% of the way to that bound: there is nothing left in SAXPY to fix, and the plain 2-D copy reached 171 GB/s, the transpose 165.

**Double precision, and division.** Table 30 gives compute capability 8.6 a "Ratio of FP32 to FP64 Throughput" of 64:1, and the Best Practices Guide (12.1) lists "single-precision instead of double-precision" among its instruction optimisations. Part 8 runs 256 dependent multiply-adds an element, as `float` and as `double`:

```
{RUN_PREC}
```

60 to 1 on laptopone, near the table's 64. 8.0 TFLOP/s is 92% of the model's peak below (2 560 cores × 2 FLOP × 1.695 GHz). A double where a float would do costs this much only where the arithmetic binds; in a kernel at the memory's roof it costs the doubled bytes. Integer division is the same story: "Integer division and modulo operations are particularly costly" (12.1.4), with shifts and masks for powers of two. Part 9 computes a row and a column from the index three ways, in a kernel that moves 8 bytes an element:

```
{RUN_INTDIV}
```

No difference at all: the kernel waits for memory, and the division hides in that wait. Write the shift where it is free to write; measure before you count instructions.
"#
    ))
    .about(
        "saxpybound",
        "With laptopone's 192 GB/s by the Best Practices Guide's formula, what is the least time, in ms, that a SAXPY over 2²⁴ floats can take (x read, y read and written)?",
        (bound_ms * 1000.0).round() / 1000.0,
        0.01,
        "ms",
        &format!(
            "12 bytes × 16 777 216 = 201 326 592 bytes, ÷ 192 × 10⁹ bytes a second = {} ms. It is a bound: no kernel moves those bytes faster than the memory delivers them. laptopone measured about 1.10 ms, {} of the bound's speed.\n\nThe tempting slip is 8 bytes an element, forgetting that y is read as well as written: 0.70 ms, a bound below anything SAXPY can reach. And the 2 FLOP an element do not enter: at 8 680 GFLOP/s they would take {} ms.",
            tidy(bound_ms, 3),
            pct(bound_ms / 1.10),
            tidy(2.0 * SAXPY_N / LAPTOP_PEAK / 1e6, 4),
        ),
    )
    .hint("Bytes an element times the number of elements, divided by bytes a second.")
    .figure(
        fig("coal-roof"),
        "A model: the roofline of *The roofline: compute bound or memory bound* for a GPU you set. Pick a kernel by its FLOP and bytes an element: SAXPY (2 FLOP, 12 bytes), the transpose (no arithmetic, 8 bytes), and a polynomial of 16 or of 256 multiply-adds (32 or 512 FLOP, 8 bytes, as part 8 of `slow.cu`). Set the bandwidth, the FP32 peak and n. It starts at laptopone's 192 GB/s by the guide's formula and a peak of 8 680 GFLOP/s, the model's choice: 2 560 CUDA cores from NVIDIA's page × 2 FLOP for a multiply-add × 1.695 GHz, the top of the page's boost range. The time shown is a bound, the larger of FLOP ÷ peak and bytes ÷ bandwidth; a real kernel is slower.",
    )
    .goal(
        "arith",
        "With laptopone's numbers as the figure starts, find the one kernel of the four that is bound by arithmetic.",
        fig("coal-roof"),
        "kernel=poly256&laptop=1&bound=compute",
        &format!(
            "The polynomial of 256 steps: 512 FLOP for 8 bytes, 64 FLOP a byte, right of laptopone's ridge at 8 680 ÷ 192 = {} FLOP a byte. Its bound for 2²² elements is 2.15 × 10⁹ FLOP ÷ 8 680 GFLOP/s = {} ms, and part 8 measured 0.268 to 0.270 ms: 92% of a peak the model took from the top of NVIDIA's clock range.\n\nThe polynomial of 16 steps, 4 FLOP a byte, is still memory bound here: it would need a ridge below 4, a GPU with more than 2 170 GB/s for this peak. SAXPY at 1 ÷ 6 FLOP a byte and the transpose at none are far left. Three of four kernels sit under the slanted roof, which is why the first half of this lesson was about bytes.",
            tidy(LAPTOP_PEAK / LAPTOP_BW, 1),
            tidy(512.0 * 4_194_304.0 / LAPTOP_PEAK / 1e6, 3),
        ),
    )
    .hint("Compute each kernel's FLOP a byte and compare it with peak ÷ bandwidth.")
    .text(&format!(
        r#"
**Too little work, and waiting.** A launch costs time before any thread runs. Neither guide gives a figure for it, so part 7 measures it: 1 000 launches of an empty kernel in a row, then 1 000 SAXPYs of 1 000 elements each against one SAXPY of a million:

```
{RUN_LAUNCH}
```

About 2 µs a launch, back to back, and the thousand small SAXPYs took the same 2 µs each: 29 times the single launch that does the same work. A launch of 4 blocks also leaves 16 of laptopone's 20 SMs idle. From Python each launch costs more again. `tiny.py`, in the training lab's environment with PyTorch 2.15.0, adds two tensors 1 000 times on 1 000 elements, against once on a million, with `torch.cuda.synchronize()` before each reading of the clock:

```
{RUN_TINY}
```

4.8 µs a call, 60 times the single call. The answer is fewer, larger launches: one kernel over the whole array, a loop inside the kernel (the histogram's `i += blockDim.x * gridDim.x`), fused operations, or batching the work as *Batching: static, dynamic, continuous* batched requests. And *Host and device: transfers and pinned memory* priced the other wait. laptopone's link is PCIe 3.0 ×8, 7.88 GB/s at its ceiling: copying SAXPY's 201 MB across it takes at least 25.6 ms, 23 times the kernel. A kernel that waits for a copy, or a loop that synchronises at every step to read one number back, is slow before any of the causes above.

**What the library does that your kernel does not.** cuBLAS's `cublasSgemm` ran the product at 5.3 TFLOP/s, 7 times the tiled kernel. Its documentation (cuBLAS v13.2) says only how it chooses: the default algorithm will "Apply Heuristics to select the GEMM algorithm" (2.2.9), the library "may automatically make use of Tensor Core capabilities wherever possible" (2.1.11), and its default math mode "is the default and highest-performance mode" (2.2.10), one that keeps "at least the same number of mantissa and exponent bits as requested", so this single-precision run did not use the Tensor Cores' TF32, which `CUBLAS_TF32_TENSOR_OP_MATH` turns on; it does not describe its kernels. Two practical points it does state: cuBLAS "uses column-major storage" (1.1), which is why `slow.cu` passes B before A to get the row-major C = AB, and the answer differed from the plain kernel by 4 × 10⁻⁶ at most, the size of a different order of float additions. When a library does the operation, the honest first step of tuning is to call it.
"#
    ))
    .text(
        r#"
**A method, in order.** Every cause above showed up as a time, and most of them as a time well under a bound you could compute. So:

1. Check the algorithm first: a product read in the wrong order, a thousand launches where one would do, or a library call you did not make costs more than any tuning recovers.
2. Measure: events, warm-up, repetitions, as *Writing and launching a kernel* did; the next lesson's profiler says where inside the kernel.
3. Find whether the kernel is bound by memory or by arithmetic: its FLOP a byte against the ridge, and its time against the bound.
4. If memory: fix the access pattern first, coalescing, layout, shared-memory staging, bank conflicts.
5. Then occupancy, if it is low enough to matter (on laptopone, below about a third, for SAXPY).
6. Then the rest: divergence, atomics, instructions.

Every number this lesson gives for laptopone is a time measured from outside the kernel, and every cause attached to it is inferred from a rule. *Profiling a GPU program* measures from inside: the sectors a load really fetched, the occupancy really achieved, the warps stalled and why. Use this page to predict what the profiler will show; trust the profiler where they differ.
"#,
    )
    .figure(
        fig("coal-doctor"),
        "Four kernels from `slow.cu`, each with what laptopone measured (the time and the useful GB/s, the median of nine runs) and what this lesson's rules say about it (the sectors a warp's loads touch, the occupancy by the formula and the occupancy API, the banks). The summaries are written for this figure from those numbers; they are not the output of a profiler. Pick a kernel, read its card, pick the cause you think explains most of its time, and press Check.",
    )
    .goal(
        "doctor",
        "Name the cause of all four kernels.",
        fig("coal-doctor"),
        "right=4&checked=1",
        "`move`: uncoalesced access. Its loads touch 32 sectors a warp and use a quarter of each; its occupancy is full. The repair is the structure of arrays: 0.28 ms instead of 1.50.\n\n`saxpyHeld`: low occupancy. Its 96 KB of shared memory, never used, leave one block of 8 warps an SM, 17%; its loads are perfect. Dropping the request gives 1.10 ms instead of 1.79.\n\n`transposeTiled`: bank conflicts. Both global accesses touch 4 sectors a warp, but the tile is read down a column, 32 lanes in one bank. Padding to [32][33] gives 0.81 ms instead of 1.09.\n\n1 000 SAXPYs of 1 000 elements: too little work a launch. 2 µs a launch is the whole time; one launch over all the data took 0.07 ms instead of 2.05. None of them was at the roof: SAXPY itself, at 95% of the bound, is the kernel with nothing to fix.",
    )
    .hint("For each card, look for the one number that is far from where it should be: sectors above 4, occupancy far below 100%, banks in use below 32, or a time that does not grow with the work.")
    .order(
        "method",
        "Put the steps of finding why a kernel is slow in the order this lesson gives.",
        &[
            "Check the algorithm and whether a library already does it",
            "Measure the kernel with events, warm-up and repetitions",
            "Decide whether it is bound by memory or by arithmetic",
            "Fix the access pattern: coalescing, layout, bank conflicts",
            "Raise occupancy if it is low enough to matter",
            "Then divergence, atomics and instructions",
        ],
        "The order follows the size of what each step can win. A different algorithm or a library call changed the product's speed by 7 times; an access pattern, by 4 to 5 times (the layout, the product's rows and columns); occupancy, by 6% until it was very low; integer division, by nothing measurable. And measuring comes before any fix, because the bound tells you whether there is anything left to win: SAXPY at 95% of its bound has nothing.\n\nThe tempting order puts occupancy first, because it is a number you can compute without running anything. On laptopone it was the cause that mattered least, until it fell to a sixth.",
    )
    .task(&format!(
        r#"
Run the pairs yourself on laptopone, in a folder of your own, with the toolkit of *Writing and launching a kernel*. Save `slow.cu`:

```cpp
{SLOW_CU}
```

```bash
. ~/cuda/env.sh
nvidia-smi                                   # nothing else on the GPU?
cat /sys/class/power_supply/A*/online        # 1: on mains power
nvcc -O2 -arch=sm_86 -std=c++17 -o slow slow.cu -lcublas -Xlinker -rpath,$CUDA_ENV/lib
nvcc -arch=sm_86 --resource-usage -c slow.cu -o /dev/null 2>&1 | grep -E "Compiling|Used"
for r in 1 2 3; do ./slow > run$r.txt; done
./slow occ                                   # one part alone: coal, layout, product, occ, div, transpose, launch, prec, intdiv, atomics
```

And `tiny.py`, in the virtual environment of *Where the time goes in a training step*:

```python
{TINY_PY}
```

Write down for each pair the two medians and their spread over the three runs, and compare each slow kernel's GB/s with the sector rule's prediction. Then change one thing and predict before you run: the particle to 16 bytes (`x, y, vx, vy`), the stride sweep at 8-byte `double`s, the held shared memory at 40 KB, the branch with a quarter of the lanes on one side. The programs need about 0.7 GB of the GPU's memory at most; on 2 GB, halve the stride part's n. laptoptwo's MX150 cannot run CUDA 13 programs (the first lesson), and laptopthree and the Mac have no Nvidia GPU.
"#
    ))
    .text(
        r#"
**What you can do now**

- Count the 32-byte sectors a warp's load touches for a stride, a misalignment, a structure field or a scatter, and predict the useful bandwidth from them.
- Turn an array of structures into a structure of arrays, choose which index of a 2-D kernel walks the row, and stage a transpose through a padded tile.
- Work out an SM's resident blocks and warps from threads, registers and shared memory on compute capability 8.6, name the limit that binds, and check it with the occupancy API.
- Say when occupancy matters and when it does not, with the guide's caution and laptopone's numbers.
- Bound a kernel's time by its bytes over the bandwidth or its FLOP over the peak, and tell which binds.
- Recognise launch overhead, divergence, bank conflicts, atomic contention, double precision and division in a kernel's time, and repair each in order of what it can win.

Next: Profiling a GPU program.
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

/// Whether `want` is the whole number `have`.
fn is(want: &str, have: u64) -> bool {
    want.parse::<u64>().is_ok_and(|w| w == have)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// A time in ms, in the unit that reads best.
fn ms(value: f64) -> String {
    if value < 0.01 {
        format!("{} µs", tidy(value * 1000.0, 2))
    } else if value < 10.0 {
        format!("{} ms", tidy(value, 3))
    } else {
        format!("{} ms", tidy(value, 1))
    }
}

// A warp's sectors.

const PATTERNS: [&str; 4] = ["structures", "arrays", "stride", "scattered"];

/// Words in the scattered array: 2^22 floats, 16 MiB.
const SCATTER_WORDS: u64 = 1 << 22;

/// The scatter of `slow.cu`: a fixed permutation of 0..2^22.
fn scatter(i: u64) -> u64 {
    u64::from((i as u32).wrapping_mul(2_654_435_761)) & (SCATTER_WORDS - 1)
}

/// One warp's load of 32 floats.
#[derive(Clone, Debug)]
pub struct Warp {
    pattern: usize,
    /// Words a structure, or the stride, 1 to 32.
    k: u32,
    /// Words past a sector boundary where the array starts, 0 to 16.
    offset: u32,
}

impl Warp {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            pattern: stop(spec.number("pattern", 0.0), 0, 3) as usize,
            k: stop(spec.number("k", 8.0), 1, 32),
            offset: stop(spec.number("offset", 0.0), 0, 16),
        }
    }

    /// The word each lane reads.
    fn words(&self) -> [u64; 32] {
        let (k, off) = (u64::from(self.k), u64::from(self.offset));
        std::array::from_fn(|l| {
            let l = l as u64;
            off + match self.pattern {
                0 | 2 => l * k,
                1 => l,
                // A warp in the middle of the grid: threads 4 096 to 4 127.
                _ => scatter(4096 + l),
            }
        })
    }

    /// The sectors touched, in order, each with the words of it that are read
    /// (bit w of the mask is word w of the sector).
    fn sectors(&self) -> Vec<(u64, u8)> {
        let mut out: Vec<(u64, u8)> = Vec::new();
        let mut words = self.words().to_vec();
        words.sort_unstable();
        for w in words {
            let (s, bit) = (w / 8, 1u8 << (w % 8));
            match out.last_mut() {
                Some((last, mask)) if *last == s => *mask |= bit,
                _ => out.push((s, bit)),
            }
        }
        out
    }

    fn used_bytes(&self) -> u64 {
        self.sectors()
            .iter()
            .map(|(_, m)| u64::from(m.count_ones()) * 4)
            .sum()
    }

    fn describe(&self) -> String {
        match self.pattern {
            0 => format!("field x of 32 particles of {} words", self.k),
            1 => "field x of 32 particles, stored as its own array".to_owned(),
            2 => format!("an array at a stride of {} words", self.k),
            _ => "a scatter over 16 MiB".to_owned(),
        }
    }
}

impl Figure for Warp {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            "a warp's 32 lanes, one float each",
        );
        for l in 0..32 {
            let x = 24.0 + f64::from(l) * 11.0;
            svg.rect((x, 24.0, 10.0, 14.0), 1.5, "lf-c1");
        }
        svg.text((20.0, 35.0), "lf-end lf-tiny lf-muted", "0");
        svg.text((380.0, 35.0), "lf-tiny lf-muted", "31");
        let sectors = self.sectors();
        svg.text(
            (8.0, 60.0),
            "lf-small lf-bold",
            &format!("the sectors it touches: {}", sectors.len()),
        );
        svg.text(
            (392.0, 60.0),
            "lf-end lf-tiny lf-muted",
            "8 words, 32 bytes each",
        );
        for (i, (_, mask)) in sectors.iter().enumerate() {
            let (col, row) = ((i % 4) as f64, (i / 4) as f64);
            let (x, y) = (12.0 + col * 96.0, 68.0 + row * 24.0);
            for w in 0..8 {
                let class = if mask & (1 << w) != 0 {
                    "lf-fill-accent"
                } else {
                    "lf-box"
                };
                svg.rect((x + f64::from(w) * 11.0, y, 10.0, 18.0), 1.5, class);
            }
        }
        let fetched = sectors.len() as u64 * 32;
        let used = self.used_bytes();
        svg.text(
            (8.0, 278.0),
            "lf-small",
            &format!("reading {}", self.describe()),
        );
        if self.offset > 0 {
            svg.text(
                (392.0, 278.0),
                "lf-end lf-small lf-muted",
                &format!("offset {} words", self.offset),
            );
        }
        let class = if sectors.len() == 4 {
            "lf-small lf-bold lf-good"
        } else if used * 2 < fetched {
            "lf-small lf-bold lf-bad"
        } else {
            "lf-small lf-bold lf-warn"
        };
        svg.text(
            (8.0, 300.0),
            class,
            &format!(
                "{} bytes fetched for {} used: {}",
                grouped(u128::from(fetched)),
                used,
                pct(used as f64 / fetched as f64)
            ),
        );
        svg.text(
            (8.0, 320.0),
            "lf-small lf-muted",
            "filled: a word a lane reads; empty: fetched, not used",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("pattern", "Layout", &PATTERNS, self.pattern),
            slider(
                "k",
                "Words a structure, or the stride",
                (1.0, 32.0, 1.0),
                f64::from(self.k),
                format!("{}", self.k),
            ),
            slider(
                "offset",
                "Offset",
                (0.0, 16.0, 1.0),
                f64::from(self.offset),
                format!("{} words", self.offset),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(p) = action.picked("pattern") {
            self.pattern = p.min(3);
        }
        if let Some(v) = action.set("k") {
            self.k = stop(v, 1, 32);
        }
        if let Some(v) = action.set("offset") {
            self.offset = stop(v, 0, 16);
        }
    }

    fn readout(&self) -> String {
        let s = self.sectors().len();
        format!(
            "The warp reads {}, starting {} past a sector boundary: it touches {} sectors, {} bytes for the 128 it uses, {} of what it fetches.",
            self.describe(),
            if self.offset == 1 {
                "1 word".to_owned()
            } else {
                format!("{} words", self.offset)
            },
            s,
            s * 32,
            pct(128.0 / (s as f64 * 32.0)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "sectors" => is(value, self.sectors().len() as u64),
            "particles" => flag(value, self.pattern < 2),
            "pattern" => value == PATTERNS[self.pattern],
            "k" => is(value, u64::from(self.k)),
            "offset" => is(value, u64::from(self.offset)),
            _ => false,
        })
    }
}

// Occupancy.

/// Resident blocks an SM of compute capability 8.6 holds, by each limit:
/// blocks, warps, registers, shared memory (`None` when none is asked).
fn limits_each(threads: u32, regs: u32, smem_bytes: u32) -> [Option<u32>; 4] {
    let w = threads.div_ceil(32);
    let per_warp = (32 * regs).div_ceil(256) * 256;
    [
        Some(16),
        Some(48 / w),
        Some(65_536 / per_warp / 4 * 4 / w),
        (smem_bytes > 0).then(|| 100 * 1024 / (smem_bytes + 1024)),
    ]
}

/// Blocks, warps and the index of the limit that binds.
fn limits(threads: u32, regs: u32, smem_bytes: u32) -> (u32, u32, usize) {
    let each = limits_each(threads, regs, smem_bytes);
    let mut best = (u32::MAX, 0);
    for (i, n) in each.iter().enumerate() {
        if let Some(n) = n
            && *n < best.0
        {
            best = (*n, i);
        }
    }
    (best.0, best.0 * threads.div_ceil(32), best.1)
}

const LIMIT_NAMES: [&str; 4] = [
    "16 blocks an SM",
    "48 warps an SM",
    "65 536 registers",
    "100 KB shared memory",
];

/// One SM's occupancy.
#[derive(Clone, Debug)]
pub struct Occ {
    threads: u32,
    regs: u32,
    /// Shared memory a block, in KB.
    smem: u32,
}

impl Occ {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            threads: stop(spec.number("threads", 256.0) / 32.0, 1, 32) * 32,
            regs: stop(spec.number("regs", 48.0), 16, 255),
            smem: stop(spec.number("smem", 0.0), 0, 99),
        }
    }

    fn now(&self) -> (u32, u32, usize) {
        limits(self.threads, self.regs, self.smem * 1024)
    }
}

impl Figure for Occ {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let each = limits_each(self.threads, self.regs, self.smem * 1024);
        let (blocks, warps, binds) = self.now();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            "the blocks each limit allows",
        );
        for (i, n) in each.iter().enumerate() {
            let y = 28.0 + i as f64 * 30.0;
            let bind = i == binds;
            svg.text(
                (8.0, y + 15.0),
                if bind { "lf-small lf-bold" } else { "lf-small" },
                LIMIT_NAMES[i],
            );
            svg.rect((150.0, y, 176.0, 20.0), 2.0, "lf-box");
            match n {
                Some(n) => {
                    let w = 176.0 * f64::from((*n).min(16)) / 16.0;
                    if w > 0.0 {
                        svg.rect(
                            (150.0, y, w, 20.0),
                            2.0,
                            if bind { "lf-fill-accent" } else { "lf-soft" },
                        );
                    }
                    svg.text(
                        (334.0, y + 15.0),
                        if bind { "lf-small lf-bold" } else { "lf-small" },
                        &format!("{n}{}", if bind { " binds" } else { "" }),
                    );
                }
                None => {
                    svg.text((334.0, y + 15.0), "lf-small lf-muted", "none");
                }
            }
        }
        svg.text((8.0, 166.0), "lf-small lf-bold", "the SM's 48 warp slots");
        let w_block = self.threads.div_ceil(32);
        for slot in 0..48u32 {
            let (col, row) = (f64::from(slot % 24), f64::from(slot / 24));
            let class = if slot < warps {
                if (slot / w_block).is_multiple_of(2) {
                    "lf-c2"
                } else {
                    "lf-c3"
                }
            } else {
                "lf-box"
            };
            svg.rect(
                (10.0 + col * 15.8, 176.0 + row * 22.0, 13.0, 18.0),
                1.5,
                class,
            );
        }
        let line = if blocks == 0 {
            "no block fits: the launch fails".to_owned()
        } else {
            format!(
                "{blocks} blocks × {w_block} warps = {warps} of 48: occupancy {}",
                pct(f64::from(warps) / 48.0)
            )
        };
        svg.text(
            (8.0, 244.0),
            if blocks == 0 {
                "lf-small lf-bold lf-bad"
            } else {
                "lf-small lf-bold"
            },
            &line,
        );
        let per_warp = (32 * self.regs).div_ceil(256) * 256;
        svg.text(
            (8.0, 266.0),
            "lf-small lf-muted",
            &format!(
                "{} registers a warp after rounding, {} a block",
                grouped(u128::from(per_warp)),
                grouped(u128::from(per_warp * w_block))
            ),
        );
        svg.text(
            (8.0, 288.0),
            "lf-small lf-muted",
            "shades mark the blocks; empty slots hold no warp",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "threads",
                "Threads a block",
                (32.0, 1024.0, 32.0),
                f64::from(self.threads),
                format!("{}", self.threads),
            ),
            slider(
                "regs",
                "Registers a thread",
                (16.0, 255.0, 1.0),
                f64::from(self.regs),
                format!("{}", self.regs),
            ),
            slider(
                "smem",
                "Shared memory a block",
                (0.0, 99.0, 1.0),
                f64::from(self.smem),
                format!("{} KB", self.smem),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("threads") {
            self.threads = stop(v / 32.0, 1, 32) * 32;
        }
        if let Some(v) = action.set("regs") {
            self.regs = stop(v, 16, 255);
        }
        if let Some(v) = action.set("smem") {
            self.smem = stop(v, 0, 99);
        }
    }

    fn readout(&self) -> String {
        let (blocks, warps, binds) = self.now();
        if blocks == 0 {
            return format!(
                "With {} threads a block at {} registers a thread, a block needs more registers than the SM has, so the launch fails.",
                self.threads, self.regs
            );
        }
        format!(
            "With {} threads a block, {} registers a thread and {} KB of shared memory a block, an SM of compute capability 8.6 holds {} blocks and {} of 48 warps, an occupancy of {}, bound by the limit of {}.",
            self.threads,
            self.regs,
            self.smem,
            blocks,
            warps,
            pct(f64::from(warps) / 48.0),
            LIMIT_NAMES[binds]
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (blocks, warps, _) = self.now();
        all_wanted(goal, |key, value| match key {
            "warps" => is(value, u64::from(warps)),
            "blocks" => is(value, u64::from(blocks)),
            "threads" => is(value, u64::from(self.threads)),
            "regs" => is(value, u64::from(self.regs)),
            "smem" => is(value, u64::from(self.smem)),
            _ => false,
        })
    }
}

// The roof.

/// A kernel by what an element costs: name, key, FLOP, bytes.
const ROOF_KERNELS: [(&str, &str, f64, f64); 4] = [
    ("SAXPY", "saxpy", 2.0, 12.0),
    ("transpose", "transpose", 0.0, 8.0),
    ("poly 16", "poly16", 32.0, 8.0),
    ("poly 256", "poly256", 512.0, 8.0),
];

/// A kernel against a device's two ceilings.
#[derive(Clone, Debug)]
pub struct Roof {
    kernel: usize,
    /// GB/s.
    bw: u32,
    /// GFLOP/s.
    peak: u32,
    /// n is 2 to this power.
    exp: u32,
}

impl Roof {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            kernel: stop(spec.number("kernel", 0.0), 0, 3) as usize,
            bw: stop(spec.number("bw", LAPTOP_BW), 50, 2100),
            peak: stop(spec.number("peak", LAPTOP_PEAK) / 10.0, 50, 2000) * 10,
            exp: stop(spec.number("exp", 24.0), 16, 28),
        }
    }

    fn k(&self) -> (&'static str, &'static str, f64, f64) {
        ROOF_KERNELS[self.kernel]
    }

    /// The two lower bounds on the time, in ms: arithmetic and memory.
    fn times(&self) -> (f64, f64) {
        let n = 2f64.powi(self.exp as i32);
        let (_, _, flop, bytes) = self.k();
        (
            flop * n / f64::from(self.peak) / 1e6,
            bytes * n / f64::from(self.bw) / 1e6,
        )
    }

    fn compute_bound(&self) -> bool {
        let (c, m) = self.times();
        c > m
    }

    fn ridge(&self) -> f64 {
        f64::from(self.peak) / f64::from(self.bw)
    }
}

const ROOF_X: (f64, f64) = (56.0, 390.0);
const ROOF_Y: (f64, f64) = (20.0, 196.0);

impl Roof {
    /// FLOP a byte, 0.01 to 1 000, on a logarithmic axis.
    fn px(intensity: f64) -> f64 {
        let l = intensity.max(0.01).log10().clamp(-2.0, 3.0);
        ROOF_X.0 + (ROOF_X.1 - ROOF_X.0) * (l + 2.0) / 5.0
    }

    /// GFLOP/s, 1 to 100 000, on a logarithmic axis.
    fn py(gflops: f64) -> f64 {
        let l = gflops.max(1.0).log10().clamp(0.0, 5.0);
        ROOF_Y.1 - (ROOF_Y.1 - ROOF_Y.0) * l / 5.0
    }
}

impl Figure for Roof {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, x1) = ROOF_X;
        let (y0, y1) = ROOF_Y;
        svg.rect((x0, y0, x1 - x0, y1 - y0), 0.0, "lf-box");
        for (g, name) in [
            (10.0, "10"),
            (100.0, "100"),
            (1000.0, "1 000"),
            (10_000.0, "10 000"),
        ] {
            let y = Self::py(g);
            svg.line((x0, y), (x1, y), "lf-rule");
            svg.text((x0 - 4.0, y + 4.0), "lf-end lf-tiny lf-muted", name);
        }
        for (i, name) in [(0.1, "0.1"), (1.0, "1"), (10.0, "10"), (100.0, "100")] {
            let x = Self::px(i);
            svg.line((x, y1), (x, y1 + 4.0), "lf-line");
            svg.text((x, y1 + 15.0), "lf-mid lf-tiny lf-muted", name);
        }
        svg.text((x1, y1 + 15.0), "lf-end lf-tiny lf-muted", "FLOP a byte");
        svg.text((x0 + 4.0, y0 + 12.0), "lf-tiny lf-muted", "GFLOP/s");
        let (bw, peak) = (f64::from(self.bw), f64::from(self.peak));
        let ridge = self.ridge();
        let left = 0.01;
        svg.line(
            (Self::px(left), Self::py(bw * left)),
            (Self::px(ridge), Self::py(peak)),
            "lf-accent-line",
        );
        svg.line(
            (Self::px(ridge), Self::py(peak)),
            (x1, Self::py(peak)),
            "lf-accent-line",
        );
        svg.line(
            (Self::px(ridge), Self::py(peak)),
            (Self::px(ridge), y1),
            "lf-rule lf-dash",
        );
        let (name, _, flop, bytes) = self.k();
        let intensity = flop / bytes;
        let attain = (bw * intensity).min(peak);
        let (cx, cy) = (Self::px(intensity), Self::py(attain));
        svg.circle((cx, cy), 5.0, "lf-dot");
        if flop == 0.0 {
            svg.text((cx + 8.0, y1 - 8.0), "lf-tiny", "no arithmetic: bytes only");
        } else {
            let anchor = if cx > 300.0 {
                "lf-end lf-small"
            } else {
                "lf-small"
            };
            let tx = if cx > 300.0 { cx - 8.0 } else { cx + 8.0 };
            svg.text((tx, cy + 16.0), anchor, name);
        }
        let (c, m) = self.times();
        svg.text(
            (8.0, 236.0),
            "lf-small lf-bold",
            &format!(
                "{}: {} FLOP and {} bytes an element, n = 2^{}",
                name,
                tidy(flop, 0),
                tidy(bytes, 0),
                self.exp
            ),
        );
        svg.text(
            (8.0, 256.0),
            "lf-small",
            &format!(
                "ridge {} FLOP a byte; the kernel's {}",
                tidy(ridge, 1),
                tidy(intensity, 2)
            ),
        );
        svg.text(
            (8.0, 276.0),
            "lf-small",
            &format!("arithmetic ≥ {}, memory ≥ {}", ms(c), ms(m)),
        );
        svg.text(
            (8.0, 300.0),
            "lf-small lf-bold",
            &format!(
                "bound by {}: no faster than {} (a bound)",
                if self.compute_bound() {
                    "arithmetic"
                } else {
                    "memory"
                },
                ms(c.max(m))
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "kernel",
                "Kernel",
                &[
                    ROOF_KERNELS[0].0,
                    ROOF_KERNELS[1].0,
                    ROOF_KERNELS[2].0,
                    ROOF_KERNELS[3].0,
                ],
                self.kernel,
            ),
            slider(
                "bw",
                "Bandwidth",
                (50.0, 2100.0, 1.0),
                f64::from(self.bw),
                format!("{} GB/s", grouped(u128::from(self.bw))),
            ),
            slider(
                "peak",
                "FP32 peak",
                (500.0, 20000.0, 10.0),
                f64::from(self.peak),
                format!("{} GFLOP/s", grouped(u128::from(self.peak))),
            ),
            slider(
                "exp",
                "Elements",
                (16.0, 28.0, 1.0),
                f64::from(self.exp),
                format!("n = 2^{}", self.exp),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("kernel") {
            self.kernel = k.min(3);
        }
        if let Some(v) = action.set("bw") {
            self.bw = stop(v, 50, 2100);
        }
        if let Some(v) = action.set("peak") {
            self.peak = stop(v / 10.0, 50, 2000) * 10;
        }
        if let Some(v) = action.set("exp") {
            self.exp = stop(v, 16, 28);
        }
    }

    fn readout(&self) -> String {
        let (name, _, flop, bytes) = self.k();
        let (c, m) = self.times();
        format!(
            "{} at {} FLOP a byte against a ridge of {} on a device of {} GB/s and {} GFLOP/s is bound by {}: for 2^{} elements no faster than {}, a bound.",
            name,
            tidy(flop / bytes, 2),
            tidy(self.ridge(), 1),
            self.bw,
            self.peak,
            if self.compute_bound() {
                "arithmetic"
            } else {
                "memory"
            },
            self.exp,
            ms(c.max(m)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "kernel" => value == self.k().1,
            "bound" => {
                value
                    == if self.compute_bound() {
                        "compute"
                    } else {
                        "memory"
                    }
            }
            "laptop" => flag(
                value,
                f64::from(self.bw) == LAPTOP_BW && f64::from(self.peak) == LAPTOP_PEAK,
            ),
            _ => false,
        })
    }
}

// The doctor.

const CAUSES: [&str; 7] = [
    "not named",
    "uncoalesced access",
    "low occupancy",
    "warp divergence",
    "bank conflicts",
    "too little work a launch",
    "at the memory roof",
];

/// A kernel's name, its card, and its cause (an index of `CAUSES`).
struct Case {
    name: &'static str,
    card: [&'static str; 5],
    cause: usize,
}

const CASES: [Case; 4] = [
    Case {
        name: "move",
        card: [
            "p.x += p.vx * dt, 2^22 particles of 32 bytes",
            "1.50 ms, 33.6 GB/s of useful bytes",
            "loads: 32 sectors a warp, 8 of 32 bytes used",
            "occupancy 100% (6 blocks of 256, 8 registers)",
            "no branch, no shared memory",
        ],
        cause: 1,
    },
    Case {
        name: "saxpyHeld",
        card: [
            "y = a·x + y, 2^24 floats, 96 KB shared a block",
            "1.79 ms, 113 GB/s of useful bytes",
            "loads: 4 sectors a warp, every byte used",
            "occupancy 17% (1 block of 256 an SM)",
            "no branch; its shared memory is never read",
        ],
        cause: 2,
    },
    Case {
        name: "transposeTiled",
        card: [
            "b = a transposed, 4 096 × 4 096, tile [32][32]",
            "1.09 ms, 123 GB/s; a plain copy: 171 GB/s",
            "global loads and stores: 4 sectors a warp",
            "occupancy 67% (1 block of 1 024 an SM)",
            "reads its tile down a column: 1 bank of 32",
        ],
        cause: 4,
    },
    Case {
        name: "1000 small saxpy",
        card: [
            "1 000 launches of y = a·x + y, 1 000 floats each",
            "2.05 ms in all, 5.8 GB/s of useful bytes",
            "loads: 4 sectors a warp, every byte used",
            "each launch: 4 blocks, on 4 of 20 SMs",
            "an empty kernel: 1.98 ms for 1 000 launches",
        ],
        cause: 5,
    },
];

/// Four kernels to diagnose.
#[derive(Clone, Debug)]
pub struct Doctor {
    at: usize,
    named: [usize; 4],
    checked: bool,
}

impl Doctor {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            at: stop(spec.number("kernel", 0.0), 0, 3) as usize,
            named: [0; 4],
            checked: false,
        }
    }

    fn right(&self) -> usize {
        (0..4).filter(|&i| self.named[i] == CASES[i].cause).count()
    }
}

impl Figure for Doctor {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let case = &CASES[self.at];
        svg.rect((6.0, 6.0, 388.0, 150.0), 6.0, "lf-box");
        svg.text(
            (16.0, 28.0),
            "lf-bold",
            &format!("{} (measured on laptopone)", case.name),
        );
        for (i, line) in case.card.iter().enumerate() {
            svg.text((16.0, 52.0 + i as f64 * 20.0), "lf-small", line);
        }
        svg.text(
            (8.0, 180.0),
            "lf-small",
            &format!("your cause: {}", CAUSES[self.named[self.at]]),
        );
        for (i, (case, &named)) in CASES.iter().zip(&self.named).enumerate() {
            let x = 6.0 + i as f64 * 98.0;
            let (class, word) = if named == 0 {
                ("lf-box", "not named")
            } else if !self.checked {
                ("lf-c1", "named")
            } else if named == case.cause {
                ("lf-fill-good", "right")
            } else {
                ("lf-fill-bad", "wrong")
            };
            let edge = if i == self.at {
                format!("{class} lf-chosen")
            } else {
                class.to_owned()
            };
            svg.rect((x, 200.0, 92.0, 46.0), 4.0, &edge);
            let short = match i {
                0 => "move",
                1 => "saxpyHeld",
                2 => "transpose",
                _ => "1000 saxpy",
            };
            svg.text((x + 46.0, 218.0), "lf-mid lf-small lf-bold", short);
            svg.text((x + 46.0, 236.0), "lf-mid lf-small", word);
        }
        svg.text(
            (8.0, 276.0),
            "lf-small lf-muted",
            if self.checked {
                "checked: change a cause to check again"
            } else {
                "press Check when all four are named"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "kernel",
                "Kernel",
                &["move", "saxpyHeld", "transpose", "1000 saxpy"],
                self.at,
            ),
            pick("cause", "Cause", &CAUSES, self.named[self.at]),
            button("check", "Check", self.named.iter().all(|&n| n > 0)),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("kernel") {
            self.at = k.min(3);
        }
        if let Some(c) = action.picked("cause") {
            self.named[self.at] = c.min(CAUSES.len() - 1);
            self.checked = false;
        }
        if action.pressed() == Some("check") && self.named.iter().all(|&n| n > 0) {
            self.checked = true;
        }
    }

    fn readout(&self) -> String {
        let named = self.named.iter().filter(|&&n| n > 0).count();
        let verdict = if self.checked {
            format!("checked: {} of 4 right", self.right())
        } else {
            "not checked yet".to_owned()
        };
        format!(
            "The card shows {}, named as {}; {} of 4 kernels named, {}.",
            CASES[self.at].name, CAUSES[self.named[self.at]], named, verdict
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "right" => self.checked && is(value, self.right() as u64),
            "checked" => flag(value, self.checked),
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

    #[test]
    fn the_lesson_holds_together() {
        let lesson = slow();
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
        }
        for step in steps {
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("coal-"), "{}", spec.id);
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
        assert_eq!(number(".sectors"), 12.0);
        assert_eq!(number(".aoswaste"), 75.0);
        assert_eq!(number(".occwarps"), 36.0);
        assert!((number(".saxpybound") - 1.049).abs() < 1e-9);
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
        assert!(!all.contains("{RUN") && !all.contains("{SLOW") && !all.contains("{CPU"));
        assert!(all.contains("Next: Profiling a GPU program."));
        assert!(!all.contains("thinkpad") && !all.contains("acer") && !all.contains("bobby"));
        assert!(!all.contains("100.69"));
        assert!(all.contains(SLOW_CU) && all.contains(RUN_OCC) && all.contains(RUN_TINY));
        assert!(
            matches!(steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
    }

    #[test]
    fn the_excerpts_are_the_programs_and_the_runs_say_what_the_text_says() {
        for part in [GATHER_CU, LAYOUT_CU, TRANSPOSE_CU, BRANCHY_CU] {
            assert!(SLOW_CU.contains(part), "{part}");
        }
        assert!(RUN_HEAD.contains("= 192.0 GB/s") && RUN_HEAD.contains("20 SMs"));
        for (s, gbs) in [
            (" 2 ", "120.0"),
            (" 4 ", "73.6"),
            (" 8 ", "41.1"),
            ("32 ", "41.1"),
        ] {
            let line = RUN_COAL
                .lines()
                .find(|l| l.contains(&format!("stride {s}")))
                .unwrap();
            assert!(line.contains(gbs), "{line}");
        }
        assert!(RUN_COAL.contains("1.562 ms"));
        assert!(RUN_LAYOUT.contains("33.6 GB/s") && RUN_LAYOUT.contains("179.4 GB/s"));
        assert!(RUN_PRODUCT.contains("15.583 ms") && RUN_PRODUCT.contains("5322.7"));
        assert!(RUN_OCC.contains("96 KB held, 1 blk/SM     1.785 ms"));
        assert!(RUN_OCC.contains("48 KB held, 2 blk/SM     1.170 ms"));
        assert!(RUN_DIV.contains("0.425 ms") || RUN_DIV.contains("0.424 ms"));
        assert!(RUN_TRANS.contains("66.5 GB/s") && RUN_TRANS.contains("164.9 GB/s"));
        assert!(RUN_LAUNCH.contains("1.979 ms") && RUN_LAUNCH.contains("2.054 ms"));
        assert!(RUN_PREC.contains("7979.7") && RUN_PREC.contains("131.9"));
        assert!(RUN_ATOM.contains("2.295 ms") && RUN_ATOM.contains("0.102 ms"));
        assert!(RUN_TINY.contains("4.782 ms") && RUN_TINY.contains("0.080 ms"));
        assert!(CPU_MATMUL.contains("A 2 + B 2 sectors; x along the row A 16 + B 1"));
        assert!(CPU_OCC.contains("held 96 KB         1 blocks,  8 warps,  16.7%"));
    }

    #[test]
    fn the_numbers_of_the_text() {
        // 192 GB/s from what the device reports.
        assert!((2.0 * 6_001_000e3_f64 * 128.0 / 8.0 / 1e9 - 192.032).abs() < 0.001);
        // The model's peak, rounded to the slider's step.
        assert!((2560.0 * 2.0 * 1.695 - 8678.4_f64).abs() < 1e-9);
        // The stride prediction at 180 GB/s.
        let p = |s: f64| 180.0 * 8.0 / (4.0 * s.min(8.0) + 4.0);
        assert!((p(2.0) - 120.0).abs() < 1e-9 && (p(4.0) - 72.0).abs() < 1e-9);
        assert!((p(8.0) - 40.0).abs() < 1e-9 && (p(32.0) - 40.0).abs() < 1e-9);
        // The array of structures at 64 bytes moved for 12 used.
        assert!((180.0 * 12.0 / 64.0 - 33.75_f64).abs() < 1e-9);
        assert!((1.496_f64 / 0.281 - 5.3).abs() < 0.05);
        // The product: x along the row against the column.
        assert!((15.583_f64 / 3.529 - 4.4).abs() < 0.05);
        assert!((5322.7_f64 / 757.9 - 7.0).abs() < 0.1);
        // The divergence model.
        assert!(((0.658_f64 + 0.193) / 2.0 - 0.4255).abs() < 1e-9);
        assert!((0.766_f64 / 0.425 - 1.8).abs() < 0.01);
        // Atomics and launches.
        assert!((2.295_f64 / 1.231 - 1.9).abs() < 0.05);
        assert!((1.231_f64 / 0.102).round() == 12.0 && (2.295_f64 / 0.102).round() == 23.0);
        assert!((2.054_f64 / 0.070).round() == 29.0);
        assert!((4.782_f64 / 0.080).round() == 60.0);
        assert!((7979.7_f64 / 131.9).round() == 60.0);
        assert!((7979.7_f64 / 8678.4 - 0.92).abs() < 0.005);
        // The link of the transfers lesson: PCIe 3.0 ×8.
        let link: f64 = 8.0 * 8.0 * 128.0 / 130.0 / 8.0;
        assert!((link - 7.877).abs() < 0.001);
        assert!((12.0 * SAXPY_N / (link * 1e9) * 1e3 - 25.56).abs() < 0.01);
        // The SAXPY bound, and the measured share of it.
        let bound = 12.0 * SAXPY_N / LAPTOP_BW / 1e6;
        assert!((bound - 1.0486).abs() < 1e-4);
        assert!((bound / 1.10 - 0.953).abs() < 0.001);
        // The ridge.
        assert!((LAPTOP_PEAK / LAPTOP_BW - 45.2).abs() < 0.05);
        assert!((512.0 * 4_194_304.0 / LAPTOP_PEAK / 1e6 - 0.247).abs() < 0.001);
    }

    #[test]
    fn the_sector_rule() {
        let w = |pattern, k, offset| Warp { pattern, k, offset }.sectors().len();
        assert_eq!(w(1, 1, 0), 4);
        assert_eq!(w(1, 1, 1), 5);
        assert_eq!(w(1, 1, 8), 4);
        assert_eq!(w(2, 2, 0), 8);
        assert_eq!(w(2, 3, 0), 12);
        assert_eq!(w(2, 4, 0), 16);
        for k in 8..=32 {
            assert_eq!(w(2, k, 0), 32);
        }
        assert_eq!(w(0, 8, 0), 32);
        assert_eq!(w(0, 1, 0), 4);
        assert_eq!(w(3, 8, 0), 32);
        let all: std::collections::BTreeSet<u64> = (0..SCATTER_WORDS).map(scatter).collect();
        assert_eq!(all.len() as u64, SCATTER_WORDS);
        let warp = Warp {
            pattern: 2,
            k: 2,
            offset: 0,
        };
        assert_eq!(warp.used_bytes(), 128);
    }

    #[test]
    fn the_warp_figure() {
        let mut f = Warp::new(&fig("coal-warp"));
        assert!(!f.reached("particles=1&sectors=4"));
        assert!(f.readout().contains("32 sectors"));
        assert!(
            f.draw()
                .contains("1\u{202f}024 bytes fetched for 128 used: 12.5%")
        );
        f.act(&choose("pattern", 1));
        assert!(f.reached("particles=1&sectors=4"));
        f.act(&set("offset", 1.0));
        assert!(f.reached("sectors=5") && !f.reached("particles=1&sectors=4"));
        f.act(&choose("pattern", 0));
        f.act(&set("offset", 0.0));
        f.act(&set("k", 1.0));
        assert!(f.reached("particles=1&sectors=4"));
        f.act(&choose("pattern", 2));
        assert!(!f.reached("particles=1&sectors=4"));
        assert_eq!(f.draw().matches("lf-fill-accent").count(), 32);
    }

    #[test]
    fn the_occupancy_rule_matches_what_the_api_said() {
        // regs.cu and slow.cu on laptopone: (threads, registers, shared, blocks).
        for (t, r, s, b) in [
            (128, 48, 0, 10),
            (256, 48, 0, 5),
            (320, 48, 0, 4),
            (512, 48, 0, 2),
            (128, 56, 0, 9),
            (256, 56, 0, 4),
            (320, 56, 0, 3),
            (128, 64, 0, 8),
            (320, 64, 0, 3),
            (512, 64, 0, 2),
            (128, 40, 0, 12),
            (320, 40, 0, 4),
            (32, 10, 0, 16),
            (1024, 10, 0, 1),
            (256, 12, 24 * 1024, 4),
            (256, 12, 32 * 1024, 3),
            (256, 12, 48 * 1024, 2),
            (256, 12, 96 * 1024, 1),
            (256, 40, 0, 6),
            (256, 36, 2048, 6),
        ] {
            assert_eq!(limits(t, r, s).0, b, "{t} {r} {s}");
        }
        // The guide's example on 7.0 (64 warps, 32 blocks): 37 registers, 128 threads, 75%.
        let w = 4;
        let per_warp = (32 * 37_u32).div_ceil(256) * 256;
        let blocks = (65_536 / per_warp / 4 * 4 / w).min(64 / w).min(32);
        assert_eq!(blocks * w * 100 / 64, 75);
        // And its second: 320 threads at 37 registers, four blocks, 63%.
        let blocks = (65_536 / per_warp / 4 * 4 / 10).min(64 / 10).min(32);
        assert_eq!((blocks, (blocks * 10 * 100_u32).div_ceil(64)), (4, 63));
        // What the occupancy API said on laptopone where the rounding to 4 matters.
        for (t, r, b) in [
            (96, 48, 13),
            (192, 48, 6),
            (224, 48, 5),
            (352, 48, 3),
            (160, 56, 7),
            (224, 64, 4),
        ] {
            assert_eq!(limits(t, r, 0).0, b, "{t} {r}");
        }
    }

    #[test]
    fn the_occupancy_figure() {
        let mut f = Occ::new(&fig("coal-occupancy"));
        assert!(!f.reached("warps=48&threads=256&smem=0"));
        assert!(f.readout().contains("5 blocks and 40 of 48 warps"));
        assert!(f.draw().contains("65 536 registers") && f.draw().contains("binds"));
        f.act(&set("threads", 128.0));
        assert!(f.reached("warps=40"));
        f.act(&set("threads", 256.0));
        f.act(&set("regs", 41.0));
        assert!(!f.reached("warps=48&threads=256&smem=0"));
        f.act(&set("regs", 40.0));
        assert!(f.reached("warps=48&threads=256&smem=0"));
        f.act(&set("smem", 48.0));
        assert!(f.reached("blocks=2&warps=16"));
        f.act(&set("smem", 0.0));
        f.act(&set("threads", 1024.0));
        f.act(&set("regs", 255.0));
        assert!(f.reached("blocks=0"));
        assert!(f.readout().contains("launch fails"));
    }

    #[test]
    fn the_roof_figure() {
        let mut f = Roof::new(&fig("coal-roof"));
        let goal = "kernel=poly256&laptop=1&bound=compute";
        assert!(!f.reached(goal));
        assert!(f.reached("kernel=saxpy&laptop=1&bound=memory"));
        assert!(f.readout().contains("1.049 ms"));
        f.act(&choose("kernel", 2));
        assert!(f.reached("bound=memory"));
        f.act(&choose("kernel", 1));
        assert!(f.reached("bound=memory") && f.draw().contains("no arithmetic"));
        f.act(&choose("kernel", 3));
        assert!(f.reached(goal));
        f.act(&set("bw", 2100.0));
        assert!(!f.reached(goal) && f.reached("bound=compute"));
        f.act(&choose("kernel", 2));
        f.act(&set("peak", 8000.0));
        assert!(f.reached("bound=compute"));
    }

    #[test]
    fn the_doctor_figure() {
        let mut f = Doctor::new(&fig("coal-doctor"));
        assert!(!f.reached("right=4&checked=1"));
        assert!(f.draw().contains("33.6 GB/s"));
        f.act(&Action::Press("check".to_owned()));
        assert!(!f.reached("checked=1"), "nothing named yet");
        for (i, case) in CASES.iter().enumerate() {
            f.act(&choose("kernel", i));
            f.act(&choose("cause", if i == 3 { 6 } else { case.cause }));
        }
        f.act(&Action::Press("check".to_owned()));
        assert!(f.reached("right=3") && !f.reached("right=4&checked=1"));
        assert!(f.draw().contains("wrong"));
        f.act(&choose("cause", 5));
        assert!(!f.reached("checked=1"));
        f.act(&Action::Press("check".to_owned()));
        assert!(f.reached("right=4&checked=1"));
        assert!(f.readout().contains("4 of 4 right"));
    }
}
