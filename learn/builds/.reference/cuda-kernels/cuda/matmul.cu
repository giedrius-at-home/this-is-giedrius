// matmul.cu: C = A·B, row-major n × n, against data/matmul: the naive kernel,
// the tiled one, and cuBLAS; times, GFLOP/s, and the occupancy API's view.
//
//   nvcc -O2 -arch=sm_86 -o cuda/matmul cuda/matmul.cu -lcublas -Xlinker -rpath,$CUDA_ENV/lib
//   cuda/matmul [data] [--extra-shared BYTES]
//
// --extra-shared launches the tiled kernel with that many bytes of dynamic
// shared memory it does not use: fewer of its blocks fit on an SM, and
// nothing else about it changes. The measure "occupancy" compares its time
// with and without.
#include "common.h"
#include <cublas_v2.h>

#define CHECK_BLAS(call) do { cublasStatus_t s_ = (call); if (s_ != CUBLAS_STATUS_SUCCESS) { \
    std::fprintf(stderr, "%s:%d: %s: cuBLAS status %d\n", __FILE__, __LINE__, #call, int(s_)); \
    std::exit(1); } } while (0)

const int TILE = 16;

// BEGIN KERNEL matmul_naive
// Thread (x, y) of the grid computes C[row][col] with row = y and col = x, the
// sum over k = 0..n of A[row][k]·B[k][col] in that order, from 0.0f.
__global__ void matmul_naive(int n, const float* A, const float* B, float* C)
{
    int row = blockIdx.y * blockDim.y + threadIdx.y;
    int col = blockIdx.x * blockDim.x + threadIdx.x;
    if (row >= n || col >= n) return;
    float sum = 0.0f;
    for (int k = 0; k < n; ++k) sum += A[row * n + k] * B[k * n + col];
    C[row * n + col] = sum;
}
// END KERNEL matmul_naive

// BEGIN KERNEL matmul_tiled
// Blocks of TILE × TILE. In each phase every thread copies one element of A's
// tile and one of B's into shared memory (0.0f past the edge), all wait, each
// adds its TILE products in k's order, and all wait again before the next
// phase overwrites the tiles.
__global__ void matmul_tiled(int n, const float* A, const float* B, float* C)
{
    __shared__ float sA[TILE][TILE];
    __shared__ float sB[TILE][TILE];
    int tx = threadIdx.x, ty = threadIdx.y;
    int row = blockIdx.y * TILE + ty, col = blockIdx.x * TILE + tx;
    float sum = 0.0f;
    for (int base = 0; base < n; base += TILE) {
        sA[ty][tx] = row < n && base + tx < n ? A[row * n + base + tx] : 0.0f;
        sB[ty][tx] = base + ty < n && col < n ? B[(base + ty) * n + col] : 0.0f;
        __syncthreads();
        for (int k = 0; k < TILE; ++k) sum += sA[ty][k] * sB[k][tx];
        __syncthreads();
    }
    if (row < n && col < n) C[row * n + col] = sum;
}
// END KERNEL matmul_tiled

int main(int argc, char** argv)
{
    std::string dir = case_dir(argc, argv, "matmul");
    Params p = read_params(dir);
    int n = int(p.integer("n"));
    double tol = p.real("tol");
    size_t extra = size_t(flag(argc, argv, "--extra-shared", 0));
    Array a = read_array(dir + "/a.f32"), b = read_array(dir + "/b.f32");
    Array want = read_array(dir + "/want.f32"), scale = read_array(dir + "/scale.f32");
    device_info();
    size_t bytes = size_t(n) * n * sizeof(float);
    double flop = 2.0 * n * n * n;
    dim3 block(TILE, TILE), grid((n + TILE - 1) / TILE, (n + TILE - 1) / TILE);
    std::printf("matmul: n = %d, %u x %u blocks of %d x %d\n", n, grid.x, grid.y, TILE, TILE);

    float *dA, *dB, *dC;
    CHECK(cudaMalloc(&dA, bytes));
    CHECK(cudaMalloc(&dB, bytes));
    CHECK(cudaMalloc(&dC, bytes));
    CHECK(cudaMemcpy(dA, a.v.data(), bytes, cudaMemcpyHostToDevice));
    CHECK(cudaMemcpy(dB, b.v.data(), bytes, cudaMemcpyHostToDevice));
    if (extra) CHECK(cudaFuncSetAttribute(matmul_tiled, cudaFuncAttributeMaxDynamicSharedMemorySize, int(extra)));
    std::vector<float> got(size_t(n) * n);
    bool ok = true;
    auto run = [&](const char* what, auto launch) {
        CHECK(cudaMemset(dC, 0, bytes));
        launch();
        written(what);
        CHECK(cudaMemcpy(got.data(), dC, bytes, cudaMemcpyDeviceToHost));
        ok &= check(what, got, want, scale, tol);
        Timing t = time_kernel(launch);
        char line[64];
        std::snprintf(line, sizeof line, "; %.1f GFLOP/s", flop / (t.median * 1e-3) / 1e9);
        print_time(what, t, line);
        return t;
    };
    Timing naive = run("naive", [&] { matmul_naive<<<grid, block>>>(n, dA, dB, dC); });
    Timing tiled = run("tiled", [&] { matmul_tiled<<<grid, block, extra>>>(n, dA, dB, dC); });

    // cuBLAS is column-major: the row-major C = A·B is the column-major
    // Cᵀ = Bᵀ·Aᵀ, so B goes first. Its default math mode, no TF32.
    cublasHandle_t h;
    CHECK_BLAS(cublasCreate(&h));
    const float one = 1.0f, zero = 0.0f;
    Timing blas = run("cublas", [&] {
        CHECK_BLAS(cublasSgemm(h, CUBLAS_OP_N, CUBLAS_OP_N, n, n, n, &one, dB, n, dA, n, &zero, dC, n));
    });
    CHECK_BLAS(cublasDestroy(h));
    std::printf("tiled / cublas %.2f; naive / tiled %.2f\n", tiled.median / blas.median, naive.median / tiled.median);
    occupancy("matmul_naive", matmul_naive, TILE * TILE, 0);
    occupancy("matmul_tiled", matmul_tiled, TILE * TILE, extra);
    CHECK(cudaFree(dA));
    CHECK(cudaFree(dB));
    CHECK(cudaFree(dC));
    return ok ? 0 : 1;
}
