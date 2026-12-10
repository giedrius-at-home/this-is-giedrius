// conv2d.cu: a 2D convolution with a (2r+1) × (2r+1) filter and zeros outside
// the image, against data/conv2d: the direct kernel and the tiled one with its
// halo; times and Mpixel/s. The library comparison is cuda/conv_torch.py.
//
//   nvcc -O2 -arch=sm_86 -o cuda/conv2d cuda/conv2d.cu
//   cuda/conv2d [data]
#include "common.h"

const int TILE = 16;

// BEGIN KERNEL conv2d_direct
// Thread (x, y) of the grid computes output pixel (x, y), if inside the
// image: for fy, then fx, in 0..k, sum += filter[fy·k + fx] · the pixel at
// (x + fx − r, y + fy − r), which is 0.0f outside the image; from 0.0f.
__global__ void conv2d_direct(int w, int h, int r, const float* in, const float* filter, float* out)
{
    int x = blockIdx.x * blockDim.x + threadIdx.x;
    int y = blockIdx.y * blockDim.y + threadIdx.y;
    if (x >= w || y >= h) return;
    int k = 2 * r + 1;
    float sum = 0.0f;
    for (int fy = 0; fy < k; ++fy)
        for (int fx = 0; fx < k; ++fx) {
            int sx = x + fx - r, sy = y + fy - r;
            float p = sx >= 0 && sx < w && sy >= 0 && sy < h ? in[sy * w + sx] : 0.0f;
            sum += filter[fy * k + fx] * p;
        }
    out[y * w + x] = sum;
}
// END KERNEL conv2d_direct

// BEGIN KERNEL conv2d_tiled
// Blocks of TILE × TILE. The block copies its tile and a halo of r on every
// side, (TILE + 2r)² pixels in dynamic shared memory, 0.0f outside the image:
// thread t copies words t, t + TILE², t + 2·TILE², … Then all wait, and each
// thread inside the image sums from shared memory in the direct kernel's order.
__global__ void conv2d_tiled(int w, int h, int r, const float* in, const float* filter, float* out)
{
    extern __shared__ float tile[];
    int side = TILE + 2 * r, k = 2 * r + 1;
    int x0 = blockIdx.x * TILE - r, y0 = blockIdx.y * TILE - r;
    for (int j = threadIdx.y * TILE + threadIdx.x; j < side * side; j += TILE * TILE) {
        int sx = x0 + j % side, sy = y0 + j / side;
        tile[j] = sx >= 0 && sx < w && sy >= 0 && sy < h ? in[sy * w + sx] : 0.0f;
    }
    __syncthreads();
    int x = blockIdx.x * TILE + threadIdx.x, y = blockIdx.y * TILE + threadIdx.y;
    if (x >= w || y >= h) return;
    float sum = 0.0f;
    for (int fy = 0; fy < k; ++fy)
        for (int fx = 0; fx < k; ++fx) sum += filter[fy * k + fx] * tile[(threadIdx.y + fy) * side + threadIdx.x + fx];
    out[y * w + x] = sum;
}
// END KERNEL conv2d_tiled

int main(int argc, char** argv)
{
    std::string dir = case_dir(argc, argv, "conv2d");
    Params p = read_params(dir);
    int w = int(p.integer("width")), h = int(p.integer("height")), r = int(p.integer("radius"));
    double tol = p.real("tol");
    if (p.get("border") != "zero") {
        std::fprintf(stderr, "this program does the zero border only\n");
        return 1;
    }
    int k = 2 * r + 1;
    Array in = read_array(dir + "/input.f32"), filter = read_array(dir + "/filter.f32");
    Array want = read_array(dir + "/want.f32"), scale = read_array(dir + "/scale.f32");
    device_info();
    size_t bytes = size_t(w) * h * sizeof(float);
    size_t halo = size_t(TILE + 2 * r) * (TILE + 2 * r) * sizeof(float);
    dim3 block(TILE, TILE), grid((w + TILE - 1) / TILE, (h + TILE - 1) / TILE);
    std::printf("conv2d: %d x %d, radius %d (%d x %d filter), %u x %u blocks of %d x %d\n", w, h, r, k, k, grid.x,
                grid.y, TILE, TILE);

    float *dIn, *dF, *dOut;
    CHECK(cudaMalloc(&dIn, bytes));
    CHECK(cudaMalloc(&dF, size_t(k) * k * sizeof(float)));
    CHECK(cudaMalloc(&dOut, bytes));
    CHECK(cudaMemcpy(dIn, in.v.data(), bytes, cudaMemcpyHostToDevice));
    CHECK(cudaMemcpy(dF, filter.v.data(), size_t(k) * k * sizeof(float), cudaMemcpyHostToDevice));
    std::vector<float> got(size_t(w) * h);
    bool ok = true;
    auto run = [&](const char* what, auto launch) {
        CHECK(cudaMemset(dOut, 0, bytes));
        launch();
        written(what);
        CHECK(cudaMemcpy(got.data(), dOut, bytes, cudaMemcpyDeviceToHost));
        ok &= check(what, got, want, scale, tol);
        Timing t = time_kernel(launch);
        char line[64];
        std::snprintf(line, sizeof line, "; %.0f Mpixel/s", double(w) * h / (t.median * 1e-3) / 1e6);
        print_time(what, t, line);
        return t;
    };
    Timing direct = run("direct", [&] { conv2d_direct<<<grid, block>>>(w, h, r, dIn, dF, dOut); });
    Timing tiled = run("tiled", [&] { conv2d_tiled<<<grid, block, halo>>>(w, h, r, dIn, dF, dOut); });
    std::printf("direct / tiled %.2f\n", direct.median / tiled.median);
    occupancy("conv2d_direct", conv2d_direct, TILE * TILE, 0);
    occupancy("conv2d_tiled", conv2d_tiled, TILE * TILE, halo);
    CHECK(cudaFree(dIn));
    CHECK(cudaFree(dF));
    CHECK(cudaFree(dOut));
    return ok ? 0 : 1;
}
