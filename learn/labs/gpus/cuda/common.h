// common.h: what the lab's matrix programs share. The matrices A and B of the
// Rust lab's src/lib.rs, a check against the file `reference` writes, timing
// with events, and what the occupancy API says about a kernel.
#pragma once
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>
#include <cuda_runtime.h>

#define CHECK(call) do { cudaError_t e_ = (call); if (e_ != cudaSuccess) { \
    std::fprintf(stderr, "%s:%d: %s: %s\n", __FILE__, __LINE__, #call, cudaGetErrorString(e_)); \
    std::exit(1); } } while (0)

// A[i] = a(i) / 32 and B[i] = b(i) / 32, i the row-major index: the same
// numbers as a_num and b_num in src/lib.rs. Every product and every sum is a
// multiple of 1/1024 that a float holds exactly, so C must match to the bit.
inline float a_val(unsigned long long i) { return float(int((i * 2654435761ull >> 13) & 63) - 32) / 32.0f; }
inline float b_val(unsigned long long i) { return float(int(((i * 2246822519ull + 374761393ull) >> 13) & 63) - 32) / 32.0f; }

inline void fill(int n, std::vector<float>& A, std::vector<float>& B)
{
    A.resize(size_t(n) * n);
    B.resize(size_t(n) * n);
    for (size_t i = 0; i < A.size(); ++i) { A[i] = a_val(i); B[i] = b_val(i); }
}

// Compare C with the expected file: its five elements, every row sum and every
// column sum, in units of 1/1024. "-" skips the check. The file's n is read and
// compared first, and every index read from the file is checked against n, so
// a file for another n is refused before anything is looked up in C.
inline bool check(int n, const std::vector<float>& C, const char* path)
{
    if (std::strcmp(path, "-") == 0) return true;
    FILE* f = std::fopen(path, "r");
    if (!f) { std::printf("cannot open %s: run `reference %d > %s` first\n", path, n, path); return false; }
    char line[256], kind[16];
    int fn = -1;
    while (fn < 0 && std::fgets(line, sizeof line, f))
        if (line[0] != '#' && std::sscanf(line, "n %d", &fn) != 1) break;
    if (fn != n) { std::fclose(f); std::printf("%s is for n = %d, not %d\n", path, fn, n); return false; }
    std::vector<long long> rows(n, 0), cols(n, 0);
    long long inexact = 0;
    for (int i = 0; i < n; ++i)
        for (int j = 0; j < n; ++j) {
            double u = double(C[size_t(i) * n + j]) * 1024.0;
            long long k = std::llround(u);
            inexact += (double(k) != u);
            rows[i] += k; cols[j] += k;
        }
    int spots = 0, spots_ok = 0, rows_ok = 0, cols_ok = 0, bad = 0;
    while (std::fgets(line, sizeof line, f)) {
        long long a, b, v;
        if (line[0] == '#') continue;
        if (std::sscanf(line, "at %lld %lld %lld", &a, &b, &v) == 3) {
            if (a < 0 || a >= n || b < 0 || b >= n) { ++bad; continue; }
            ++spots; spots_ok += std::llround(double(C[size_t(a) * n + b]) * 1024.0) == v;
        } else if (std::sscanf(line, "%15s %lld %lld", kind, &a, &v) == 3) {
            if (a < 0 || a >= n) { ++bad; continue; }
            if (!std::strcmp(kind, "row")) rows_ok += rows[a] == v;
            if (!std::strcmp(kind, "col")) cols_ok += cols[a] == v;
        }
    }
    std::fclose(f);
    if (bad) { std::printf("%s has %d lines with an index outside 0 to %d\n", path, bad, n - 1); return false; }
    std::printf("check against %s: %d of %d elements, %d of %d row sums, %d of %d column sums equal; "
                "%lld elements not a multiple of 1/1024\n",
                path, spots_ok, spots, rows_ok, n, cols_ok, n, inexact);
    return spots_ok == spots && rows_ok == n && cols_ok == n && inexact == 0;
}

// One warm-up launch, then 9 timed with events: prints and returns the median in ms.
template <class F> float timeit(const char* name, double flop, F launch)
{
    cudaEvent_t t0, t1;
    CHECK(cudaEventCreate(&t0)); CHECK(cudaEventCreate(&t1));
    launch();
    CHECK(cudaGetLastError());
    CHECK(cudaDeviceSynchronize());
    std::vector<float> t;
    for (int r = 0; r < 9; ++r) {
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
    std::printf("%s: %.3f ms (min %.3f, max %.3f), %.1f GFLOP/s\n", name, t[4], t[0], t[8], flop / t[4] / 1e6);
    CHECK(cudaEventDestroy(t0)); CHECK(cudaEventDestroy(t1));
    return t[4];
}

// Registers and static shared memory of a kernel, and the blocks of `threads`
// the occupancy API says an SM holds.
template <class K> void describe(const char* name, K kernel, int threads)
{
    cudaFuncAttributes a;
    CHECK(cudaFuncGetAttributes(&a, kernel));
    int blocks;
    CHECK(cudaOccupancyMaxActiveBlocksPerMultiprocessor(&blocks, kernel, threads, 0));
    std::printf("%s: %d registers a thread, %zu bytes of shared memory a block; occupancy API: %d blocks of %d an SM\n",
                name, a.numRegs, a.sharedSizeBytes, blocks, threads);
}

// Repeat `launch` for about `seconds` (for watching clocks and temperature).
template <class F> void repeat(double seconds, F launch)
{
    if (seconds <= 0) return;
    cudaEvent_t t0, t1;
    CHECK(cudaEventCreate(&t0)); CHECK(cudaEventCreate(&t1));
    CHECK(cudaEventRecord(t0));
    float ms = 0;
    long count = 0;
    while (ms < seconds * 1e3) {
        for (int k = 0; k < 10; ++k) launch();
        count += 10;
        CHECK(cudaEventRecord(t1));
        CHECK(cudaEventSynchronize(t1));
        CHECK(cudaEventElapsedTime(&ms, t0, t1));
    }
    CHECK(cudaGetLastError());
    std::printf("repeated %ld times in %.1f s: %.3f ms each\n", count, ms / 1e3, ms / count);
}
