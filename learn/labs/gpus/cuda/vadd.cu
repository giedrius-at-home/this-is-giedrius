// vadd.cu: c = a + b on the GPU, checked against the CPU; then timed three ways.
//   ./vadd          checks n = 1, 255, 256, 257, 1000, 1000003 and 2^24
//   ./vadd time     times one launch on 2^24 elements: a host clock alone, a host clock
//                   with cudaDeviceSynchronize, and CUDA events (median of 7 after a warm-up)
#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>
#include <cuda_runtime.h>

#define CHECK(call) do { cudaError_t e_ = (call); if (e_ != cudaSuccess) { \
    std::fprintf(stderr, "%s:%d: %s: %s\n", __FILE__, __LINE__, #call, cudaGetErrorString(e_)); \
    std::exit(1); } } while (0)

__global__ void vadd(const float* a, const float* b, float* c, int n)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) c[i] = a[i] + b[i];
}

double host_ms()
{
    using namespace std::chrono;
    return duration<double, std::milli>(steady_clock::now().time_since_epoch()).count();
}

// Median, min and max of v, in place.
void stats(const char* name, std::vector<double> v)
{
    std::sort(v.begin(), v.end());
    std::printf("  %-28s %8.3f ms (min %.3f, max %.3f)\n", name, v[v.size() / 2], v.front(), v.back());
}

int main(int argc, char** argv)
{
    cudaDeviceProp p;
    CHECK(cudaGetDeviceProperties(&p, 0));
    std::printf("%s, compute capability %d.%d, %d SMs\n", p.name, p.major, p.minor, p.multiProcessorCount);
    const bool timing = argc > 1 && !std::strcmp(argv[1], "time");
    const int threads = 256, big = 1 << 24;
    std::vector<int> sizes = {1, 255, 256, 257, 1000, 1000003, big};
    if (timing) sizes = {big};

    for (int n : sizes) {
        size_t bytes = size_t(n) * sizeof(float);
        std::vector<float> a(n), b(n), c(n);
        for (int i = 0; i < n; ++i) { a[i] = std::sin(0.001f * i); b[i] = std::cos(0.003f * i); }
        float *da, *db, *dc;
        CHECK(cudaMalloc(&da, bytes)); CHECK(cudaMalloc(&db, bytes)); CHECK(cudaMalloc(&dc, bytes));
        CHECK(cudaMemcpy(da, a.data(), bytes, cudaMemcpyHostToDevice));
        CHECK(cudaMemcpy(db, b.data(), bytes, cudaMemcpyHostToDevice));
        int blocks = (n + threads - 1) / threads;
        vadd<<<blocks, threads>>>(da, db, dc, n);
        CHECK(cudaGetLastError());
        CHECK(cudaDeviceSynchronize());
        CHECK(cudaMemcpy(c.data(), dc, bytes, cudaMemcpyDeviceToHost));
        int same = 0;
        for (int i = 0; i < n; ++i) same += c[i] == a[i] + b[i];
        std::printf("n = %8d: %5d blocks, %8d of %8d equal to the CPU\n", n, blocks, same, n);

        if (timing) {
            std::vector<double> bare, synced, events;
            cudaEvent_t t0, t1;
            CHECK(cudaEventCreate(&t0)); CHECK(cudaEventCreate(&t1));
            for (int r = 0; r < 7; ++r) {
                double s = host_ms();
                vadd<<<blocks, threads>>>(da, db, dc, n);
                bare.push_back(host_ms() - s);         // wrong: the launch has only been queued
                CHECK(cudaDeviceSynchronize());

                CHECK(cudaDeviceSynchronize());        // nothing pending before the clock starts
                s = host_ms();
                vadd<<<blocks, threads>>>(da, db, dc, n);
                CHECK(cudaDeviceSynchronize());        // wait for the kernel before the clock stops
                synced.push_back(host_ms() - s);

                CHECK(cudaEventRecord(t0));
                vadd<<<blocks, threads>>>(da, db, dc, n);
                CHECK(cudaEventRecord(t1));
                CHECK(cudaEventSynchronize(t1));
                float ms;
                CHECK(cudaEventElapsedTime(&ms, t0, t1));
                events.push_back(ms);
            }
            stats("host clock, no sync", bare);
            stats("host clock, synchronised", synced);
            stats("CUDA events", events);
            std::sort(events.begin(), events.end());
            std::printf("  12 bytes an element by events: %.0f GB/s\n", 12.0 * n / events[3] / 1e6);
        }
        CHECK(cudaFree(da)); CHECK(cudaFree(db)); CHECK(cudaFree(dc));
    }
    return 0;
}
