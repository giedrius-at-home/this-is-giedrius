// matmul_naive.cu: C = A B, one thread an element of C, reading A and B from global memory.
//   ./matmul_naive N expected-N.txt [SECONDS]
#include "common.h"

__global__ void matmul(const float* A, const float* B, float* C, int n)
{
    int row = blockIdx.y * blockDim.y + threadIdx.y;
    int col = blockIdx.x * blockDim.x + threadIdx.x;   // x along the column: a warp reads B along a row
    if (row < n && col < n) {
        float sum = 0.0f;
        for (int k = 0; k < n; ++k) sum += A[size_t(row) * n + k] * B[size_t(k) * n + col];
        C[size_t(row) * n + col] = sum;
    }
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

    dim3 block(16, 16), grid((n + 15) / 16, (n + 15) / 16);
    describe("matmul", matmul, 256);
    std::printf("n = %d, %d x %d blocks of 16 x 16\n", n, grid.x, grid.y);
    timeit("naive", 2.0 * n * n * double(n), [&] { matmul<<<grid, block>>>(dA, dB, dC, n); });
    repeat(seconds, [&] { matmul<<<grid, block>>>(dA, dB, dC, n); });
    CHECK(cudaMemcpy(C.data(), dC, bytes, cudaMemcpyDeviceToHost));
    bool ok = check(n, C, expected);
    CHECK(cudaFree(dA)); CHECK(cudaFree(dB)); CHECK(cudaFree(dC));
    return ok ? 0 : 1;
}
