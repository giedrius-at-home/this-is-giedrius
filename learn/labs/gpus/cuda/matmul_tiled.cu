// matmul_tiled.cu: C = A B through 16 x 16 tiles of A and B in shared memory, for any n:
// a tile's elements past the edge are loaded as 0, and only threads inside C write.
//   ./matmul_tiled N expected-N.txt [SECONDS]
#include "common.h"

#define T 16

__global__ void matmulTiled(const float* A, const float* B, float* C, int n)
{
    __shared__ float sA[T][T];
    __shared__ float sB[T][T];
    int row = blockIdx.y * T + threadIdx.y;
    int col = blockIdx.x * T + threadIdx.x;
    float sum = 0.0f;
    for (int p = 0; p < (n + T - 1) / T; ++p) {
        int ka = p * T + threadIdx.x, kb = p * T + threadIdx.y;
        sA[threadIdx.y][threadIdx.x] = (row < n && ka < n) ? A[size_t(row) * n + ka] : 0.0f;
        sB[threadIdx.y][threadIdx.x] = (kb < n && col < n) ? B[size_t(kb) * n + col] : 0.0f;
        __syncthreads();                       // both tiles whole before anyone reads them
        for (int k = 0; k < T; ++k) sum += sA[threadIdx.y][k] * sB[k][threadIdx.x];
        __syncthreads();                       // nobody reads them before the next load
    }
    if (row < n && col < n) C[size_t(row) * n + col] = sum;
}

int main(int argc, char** argv)
{
    int n = argc > 1 ? std::atoi(argv[1]) : 1024;
    const char* expected = argc > 2 ? argv[2] : "-";
    double seconds = argc > 3 ? std::atof(argv[3]) : 0;
    std::vector<float> A, B, C(size_t(n) * n);
    fill(n, A, B);
    size_t bytes = A.size() * sizeof(float);
    float *dA, *dB, *dC;
    CHECK(cudaMalloc(&dA, bytes)); CHECK(cudaMalloc(&dB, bytes)); CHECK(cudaMalloc(&dC, bytes));
    CHECK(cudaMemcpy(dA, A.data(), bytes, cudaMemcpyHostToDevice));
    CHECK(cudaMemcpy(dB, B.data(), bytes, cudaMemcpyHostToDevice));
    CHECK(cudaMemset(dC, 0, bytes));

    dim3 block(T, T), grid((n + T - 1) / T, (n + T - 1) / T);
    describe("matmulTiled", matmulTiled, T * T);
    std::printf("n = %d, %d x %d blocks of %d x %d\n", n, grid.x, grid.y, T, T);
    timeit("tiled", 2.0 * n * n * double(n), [&] { matmulTiled<<<grid, block>>>(dA, dB, dC, n); });
    repeat(seconds, [&] { matmulTiled<<<grid, block>>>(dA, dB, dC, n); });
    CHECK(cudaMemcpy(C.data(), dC, bytes, cudaMemcpyDeviceToHost));
    bool ok = check(n, C, expected);
    CHECK(cudaFree(dA)); CHECK(cudaFree(dB)); CHECK(cudaFree(dC));
    return ok ? 0 : 1;
}
