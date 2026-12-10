// matmul_blas.cu: C = A B by cuBLAS's single-precision GEMM.
//   ./matmul_blas N expected-N.txt [SECONDS]
// cuBLAS stores matrices by column. A row-major C = A B is, read by columns,
// C^T = B^T A^T: so pass B first and A second, and nothing is transposed.
#include "common.h"
#include <cublas_v2.h>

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

    cublasHandle_t h;
    if (cublasCreate(&h) != CUBLAS_STATUS_SUCCESS) { std::printf("cublasCreate failed\n"); return 1; }
    int version;
    cublasGetVersion(h, &version);
    std::printf("cuBLAS %d, n = %d\n", version, n);
    const float one = 1.0f, zero = 0.0f;
    cublasStatus_t status = CUBLAS_STATUS_SUCCESS;
    auto gemm = [&] {
        cublasStatus_t s = cublasSgemm(h, CUBLAS_OP_N, CUBLAS_OP_N, n, n, n, &one, dB, n, dA, n, &zero, dC, n);
        if (s != CUBLAS_STATUS_SUCCESS) status = s;
    };
    timeit("cublasSgemm", 2.0 * n * n * double(n), gemm);
    repeat(seconds, gemm);
    if (status != CUBLAS_STATUS_SUCCESS) { std::printf("cublasSgemm: status %d\n", int(status)); return 1; }
    CHECK(cudaMemcpy(C.data(), dC, bytes, cudaMemcpyDeviceToHost));
    bool ok = check(n, C, expected);
    cublasDestroy(h);
    CHECK(cudaFree(dA)); CHECK(cudaFree(dB)); CHECK(cudaFree(dC));
    return ok ? 0 : 1;
}
