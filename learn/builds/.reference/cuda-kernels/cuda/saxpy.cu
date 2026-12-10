// saxpy.cu: y = a·x + y on the GPU, against data/saxpy; the kernel's time
// against the bandwidth bound, and the copies' share of the whole run with
// pageable and with pinned host memory.
//
//   nvcc -O2 -arch=sm_86 -o cuda/saxpy cuda/saxpy.cu
//   cuda/saxpy [data]
#include "common.h"

const int THREADS = 256;

// BEGIN KERNEL saxpy
// Element i = blockIdx.x · blockDim.x + threadIdx.x, if i < n: y[i] = a·x[i] + y[i].
__global__ void saxpy(int n, float a, const float* x, float* y)
{
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) y[i] = a * x[i] + y[i];
}
// END KERNEL saxpy

int main(int argc, char** argv)
{
    std::string dir = case_dir(argc, argv, "saxpy");
    Params p = read_params(dir);
    int n = int(p.integer("n"));
    float a = float(p.real("a"));
    double tol = p.real("tol");
    Array x = read_array(dir + "/x.f32"), y = read_array(dir + "/y.f32");
    Array want = read_array(dir + "/want.f32"), scale = read_array(dir + "/scale.f32");
    double gbs = device_info();
    size_t bytes = size_t(n) * sizeof(float);
    int blocks = (n + THREADS - 1) / THREADS;
    std::printf("saxpy: n = %d, a = %g, %d blocks of %d\n", n, a, blocks, THREADS);

    float *dx, *dy;
    CHECK(cudaMalloc(&dx, bytes));
    CHECK(cudaMalloc(&dy, bytes));
    CHECK(cudaMemcpy(dx, x.v.data(), bytes, cudaMemcpyHostToDevice));
    CHECK(cudaMemcpy(dy, y.v.data(), bytes, cudaMemcpyHostToDevice));
    saxpy<<<blocks, THREADS>>>(n, a, dx, dy);
    written("saxpy");
    std::vector<float> got(n);
    CHECK(cudaMemcpy(got.data(), dy, bytes, cudaMemcpyDeviceToHost));
    bool ok = check("saxpy", got, want, scale, tol);

    // The kernel alone. It changes y each time; the time does not care.
    Timing k = time_kernel([&] { saxpy<<<blocks, THREADS>>>(n, a, dx, dy); });
    double bound = 3.0 * bytes / (gbs * 1e9) * 1e3;
    char extra[160];
    std::snprintf(extra, sizeof extra, "; %.1f GB/s; the bound %.3f ms; time / bound %.2f",
                  3.0 * bytes / (k.median * 1e-3) / 1e9, bound, k.median / bound);
    print_time("kernel", k, extra);
    occupancy("saxpy", saxpy, THREADS, 0);

    // The whole run: copy x and y over, the kernel, copy y back; events
    // between the parts. Pageable memory (the vectors), then pinned.
    float *px, *py;
    CHECK(cudaMallocHost(&px, bytes));
    CHECK(cudaMallocHost(&py, bytes));
    std::memcpy(px, x.v.data(), bytes);
    std::memcpy(py, y.v.data(), bytes);
    cudaEvent_t e[4];
    for (auto& ev : e) CHECK(cudaEventCreate(&ev));
    for (int pinned = 0; pinned < 2; ++pinned) {
        const float* hx = pinned ? px : x.v.data();
        float* hy = pinned ? py : got.data();
        std::vector<float> to, run, from, whole;
        for (int r = 0; r <= RUNS; ++r) {  // run 0 is the warm-up
            CHECK(cudaEventRecord(e[0]));
            CHECK(cudaMemcpy(dx, hx, bytes, cudaMemcpyHostToDevice));
            CHECK(cudaMemcpy(dy, hy, bytes, cudaMemcpyHostToDevice));
            CHECK(cudaEventRecord(e[1]));
            saxpy<<<blocks, THREADS>>>(n, a, dx, dy);
            CHECK(cudaEventRecord(e[2]));
            CHECK(cudaMemcpy(hy, dy, bytes, cudaMemcpyDeviceToHost));
            CHECK(cudaEventRecord(e[3]));
            CHECK(cudaEventSynchronize(e[3]));
            CHECK(cudaGetLastError());
            float t[3], all;
            for (int s = 0; s < 3; ++s) CHECK(cudaEventElapsedTime(&t[s], e[s], e[s + 1]));
            CHECK(cudaEventElapsedTime(&all, e[0], e[3]));
            if (r == 0) continue;
            to.push_back(t[0]);
            run.push_back(t[1]);
            from.push_back(t[2]);
            whole.push_back(all);
        }
        // The share of each run, then its median, so that one slow copy
        // does not pair with another run's kernel.
        std::vector<float> share;
        for (int r = 0; r < RUNS; ++r) share.push_back(100.0f * (to[r] + from[r]) / whole[r]);
        Timing s = summary(share);
        std::printf("%s host memory:\n", pinned ? "pinned" : "pageable");
        print_time("  x and y to the GPU", summary(to));
        print_time("  the kernel", summary(run));
        print_time("  y back", summary(from));
        print_time("  the whole run", summary(whole));
        std::printf("  the copies' share: median %.1f%% (%.1f to %.1f)\n", s.median, s.min, s.max);
    }
    for (auto& ev : e) CHECK(cudaEventDestroy(ev));
    CHECK(cudaFreeHost(px));
    CHECK(cudaFreeHost(py));
    CHECK(cudaFree(dx));
    CHECK(cudaFree(dy));
    return ok ? 0 : 1;
}
