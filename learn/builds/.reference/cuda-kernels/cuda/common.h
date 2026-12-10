// common.h: what the three CUDA programs share, given and not to be changed.
// The reader of the .f32 files and params.txt that `cargo run --release --
// data` writes, the check against want and scale, timing with events, what the
// device says about itself, what the occupancy API says about a kernel, and
// NOT_WRITTEN(), which an unfinished kernel body calls so that its program
// says so and stops instead of checking garbage.
#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <map>
#include <string>
#include <vector>
#include <cuda_runtime.h>

#define CHECK(call) do { cudaError_t e_ = (call); if (e_ != cudaSuccess) { \
    std::fprintf(stderr, "%s:%d: %s: %s\n", __FILE__, __LINE__, #call, cudaGetErrorString(e_)); \
    std::exit(1); } } while (0)

// A kernel whose body is not written yet stores its line here and returns.
__device__ int ck_unwritten;
#define NOT_WRITTEN() do { ck_unwritten = __LINE__; return; } while (0)

// After a kernel's first launch: waits for it, and if its body called
// NOT_WRITTEN(), says so and ends the program with status 2.
inline void written(const char* kernel)
{
    CHECK(cudaGetLastError());
    CHECK(cudaDeviceSynchronize());
    int line = 0;
    CHECK(cudaMemcpyFromSymbol(&line, ck_unwritten, sizeof line));
    if (line != 0) {
        std::fprintf(stderr, "%s: not written yet (NOT_WRITTEN() at line %d): write its body, "
                             "compile again and run again\n", kernel, line);
        std::exit(2);
    }
}

// One array of a case: rows × cols floats, row-major.
struct Array {
    uint32_t rows = 0, cols = 0;
    std::vector<float> v;
};

// Reads a .f32 file: "CKF1", rows and cols as little-endian u32, a reserved
// u32 that is 0, then rows × cols little-endian f32. Ends the program with a
// message if the file is missing or not in that form. (Every GPU this course
// runs on is little-endian, so the bytes are copied as they are.)
inline Array read_array(const std::string& path)
{
    FILE* f = std::fopen(path.c_str(), "rb");
    if (!f) {
        std::fprintf(stderr, "cannot open %s: run `cargo run --release -- data` in the crate first\n", path.c_str());
        std::exit(1);
    }
    std::vector<unsigned char> bytes;
    unsigned char buf[1 << 16];
    size_t got;
    while ((got = std::fread(buf, 1, sizeof buf, f)) > 0) bytes.insert(bytes.end(), buf, buf + got);
    std::fclose(f);
    auto word = [&](size_t at) { uint32_t w; std::memcpy(&w, &bytes[at], 4); return w; };
    if (bytes.size() < 16 || std::memcmp(bytes.data(), "CKF1", 4) != 0 || word(12) != 0) {
        std::fprintf(stderr, "%s is not a .f32 file of this build\n", path.c_str());
        std::exit(1);
    }
    Array a;
    a.rows = word(4);
    a.cols = word(8);
    size_t n = size_t(a.rows) * a.cols;
    if (bytes.size() != 16 + 4 * n) {
        std::fprintf(stderr, "%s: %zu bytes, but %u × %u floats need %zu\n", path.c_str(), bytes.size(),
                     a.rows, a.cols, 16 + 4 * n);
        std::exit(1);
    }
    a.v.resize(n);
    if (n) std::memcpy(a.v.data(), &bytes[16], 4 * n);
    return a;
}

// A case's params.txt: one "key value" a line.
struct Params {
    std::map<std::string, std::string> kv;
    std::string dir;
    const std::string& get(const char* key) const
    {
        auto it = kv.find(key);
        if (it == kv.end()) {
            std::fprintf(stderr, "%s/params.txt has no %s\n", dir.c_str(), key);
            std::exit(1);
        }
        return it->second;
    }
    long long integer(const char* key) const { return std::atoll(get(key).c_str()); }
    double real(const char* key) const { return std::atof(get(key).c_str()); }
};

inline Params read_params(const std::string& dir)
{
    Params p;
    p.dir = dir;
    std::string path = dir + "/params.txt";
    FILE* f = std::fopen(path.c_str(), "r");
    if (!f) {
        std::fprintf(stderr, "cannot open %s: run `cargo run --release -- data` in the crate first\n", path.c_str());
        std::exit(1);
    }
    char key[64], value[64];
    while (std::fscanf(f, "%63s %63s", key, value) == 2) p.kv[key] = value;
    std::fclose(f);
    return p;
}

// The check of the Rust half's data::check: element i passes when
// |got − want| ≤ tol · u · scale, u = 2⁻²⁴. Prints one line, returns whether
// every element passed.
inline bool check(const char* what, const std::vector<float>& got, const Array& want, const Array& scale, double tol)
{
    const double u = std::ldexp(1.0, -24);
    size_t bad = 0, first = 0;
    double worst = 0;
    for (size_t i = 0; i < got.size(); ++i) {
        double err = std::fabs(double(got[i]) - double(want.v[i]));
        double units = err == 0 ? 0 : (scale.v[i] == 0 || std::isnan(err) ? INFINITY : err / (u * scale.v[i]));
        if (units > tol) { if (!bad) first = i; ++bad; }
        worst = std::max(worst, units);
    }
    if (bad)
        std::printf("check %-8s FAILED: %zu of %zu elements past %.0f units, the first at %zu "
                    "(got %.9g, want %.9g); worst %.1f\n",
                    what, bad, got.size(), tol, first, got[first], want.v[first], worst);
    else
        std::printf("check %-8s passed: worst %.2f units of %.0f\n", what, worst, tol);
    return bad == 0;
}

// The median, the least and the most of some times.
struct Timing {
    float median, min, max;
};

inline Timing summary(std::vector<float> ms)
{
    std::sort(ms.begin(), ms.end());
    return {ms[ms.size() / 2], ms.front(), ms.back()};
}

const int RUNS = 9;

// One warm-up call of `launch`, then RUNS timed with events around each.
template <class F> Timing time_kernel(F launch)
{
    cudaEvent_t t0, t1;
    CHECK(cudaEventCreate(&t0));
    CHECK(cudaEventCreate(&t1));
    launch();
    CHECK(cudaGetLastError());
    std::vector<float> ms;
    for (int r = 0; r < RUNS; ++r) {
        CHECK(cudaEventRecord(t0));
        launch();
        CHECK(cudaEventRecord(t1));
        CHECK(cudaEventSynchronize(t1));
        CHECK(cudaGetLastError());
        float t;
        CHECK(cudaEventElapsedTime(&t, t0, t1));
        ms.push_back(t);
    }
    CHECK(cudaEventDestroy(t0));
    CHECK(cudaEventDestroy(t1));
    return summary(ms);
}

inline void print_time(const char* what, Timing t, const char* extra = "")
{
    std::printf("%-26s median %8.3f ms (%.3f to %.3f over %d runs)%s\n", what, t.median, t.min, t.max, RUNS, extra);
}

// Name, compute capability, SMs, and the peak bandwidth by the Best Practices
// Guide's formula: 2 × memory clock × bus width ÷ 8. Returns it in GB/s.
inline double device_info()
{
    int dev = 0, major, minor, sms, clock_khz, width_bits;
    cudaDeviceProp prop;
    CHECK(cudaGetDevice(&dev));
    CHECK(cudaGetDeviceProperties(&prop, dev));
    CHECK(cudaDeviceGetAttribute(&major, cudaDevAttrComputeCapabilityMajor, dev));
    CHECK(cudaDeviceGetAttribute(&minor, cudaDevAttrComputeCapabilityMinor, dev));
    CHECK(cudaDeviceGetAttribute(&sms, cudaDevAttrMultiProcessorCount, dev));
    CHECK(cudaDeviceGetAttribute(&clock_khz, cudaDevAttrMemoryClockRate, dev));
    CHECK(cudaDeviceGetAttribute(&width_bits, cudaDevAttrGlobalMemoryBusWidth, dev));
    int runtime, driver;
    CHECK(cudaRuntimeGetVersion(&runtime));
    CHECK(cudaDriverGetVersion(&driver));
    double gbs = 2.0 * clock_khz * 1e3 * width_bits / 8 / 1e9;
    std::printf("%s, compute capability %d.%d, %d SMs; runtime %d, driver API %d\n", prop.name, major, minor, sms,
                runtime, driver);
    std::printf("peak bandwidth by the formula: 2 x %d kHz x %d bits / 8 = %.1f GB/s\n", clock_khz, width_bits, gbs);
    return gbs;
}

// What the occupancy API says about a kernel in blocks of `threads` with
// `shared` bytes of dynamic shared memory: blocks and warps an SM, the
// fraction of the SM's warps, and the kernel's registers and static shared
// memory. The no-root stand-in for Nsight Compute's occupancy section.
template <class K> void occupancy(const char* what, K kernel, int threads, size_t shared)
{
    int dev = 0, blocks = 0, max_threads = 0;
    CHECK(cudaGetDevice(&dev));
    CHECK(cudaOccupancyMaxActiveBlocksPerMultiprocessor(&blocks, kernel, threads, shared));
    CHECK(cudaDeviceGetAttribute(&max_threads, cudaDevAttrMaxThreadsPerMultiProcessor, dev));
    cudaFuncAttributes attr;
    CHECK(cudaFuncGetAttributes(&attr, kernel));
    int warps = blocks * ((threads + 31) / 32), max_warps = max_threads / 32;
    std::printf("occupancy %-16s %d threads, %d registers, %zu + %zu bytes shared: %d blocks, %d of %d warps "
                "an SM (%.1f%%)\n",
                what, threads, attr.numRegs, attr.sharedSizeBytes, shared, blocks, warps, max_warps,
                100.0 * warps / max_warps);
}

// argv[1], or "data", then "/" and the case's name.
inline std::string case_dir(int argc, char** argv, const char* name)
{
    std::string root = argc > 1 && argv[1][0] != '-' ? argv[1] : "data";
    return root + "/" + name;
}

// The value after `flag` among the arguments, or `fallback`.
inline long long flag(int argc, char** argv, const char* name, long long fallback)
{
    for (int i = 1; i + 1 < argc; ++i)
        if (!std::strcmp(argv[i], name)) return std::atoll(argv[i + 1]);
    return fallback;
}
