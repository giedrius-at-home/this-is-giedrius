//! Lesson 8: mixed precision and tensor cores.
//!
//! Its figures: a roofline of laptopone with a CUDA-core ceiling and a
//! tensor-core ceiling, four kernels in single and half precision, and the
//! bound of each before and after; a matrix product described by its type,
//! its shapes and the GPU, checked against the documented conditions for
//! the tensor-core path; two numbers rounded to TF32's 10 stored mantissa
//! bits by real bit arithmetic, with the error of their product; and a small
//! network whose layers autocast sorts by PyTorch's lists, with the bytes of
//! their outputs.
//!
//! The course's CUDA release is 13.2. Sources, all read on 10 December
//! 2026: NVIDIA's CUDA Programming Guide v13.2 from the documentation
//! archive (section 5.4.11, Warp Matrix Functions); the NVIDIA Ampere GPU
//! Architecture Tuning Guide v13.2 (1.4.1.5, 1.4.1.6); the cuBLAS
//! documentation in the 13.2 archive (2.1.10, 2.1.11, 2.2.9, 2.2.10,
//! 2.2.11, 2.3.1) and the header `cublas_api.h` of cuBLAS 13.4.1 on
//! laptopone for `cublasGemmEx`; the CUDA C++ Best Practices Guide v13.2
//! (12.1); NVIDIA's Deep Learning Performance guides "Train With Mixed
//! Precision", "Matrix Multiplication Background" and "Convolutional
//! Layers" (each "Last updated on Feb 1, 2023"); the NVIDIA Ampere GA102
//! GPU Architecture whitepaper (v2: Tables 2, 3 and 6 and the section on
//! third-generation Tensor Cores); NVIDIA's GeForce RTX 30 series laptops
//! page; the TensorRT 11.5.0 documentation (updated 18 November 2026);
//! PyTorch 2.15: the note "CUDA semantics" (TF32 and reduced-precision
//! sections), `torch.set_float32_matmul_precision`, `torch.backends`,
//! `torch.memory_format` in "Tensor Attributes", `torch.compile`,
//! `torch.cuda.is_bf16_supported`, and the tutorials "Channels Last Memory
//! Format in PyTorch" and "Performance Tuning Guide" as served with 2.15.0.
//!
//! Run for the lesson on laptopone (RTX 3050 Ti Laptop GPU, driver
//! 595.112.07, CUDA 13.2 Update 2, cuBLAS 13.4.1, PyTorch 2.15.0+cu132):
//! `info.py`, `mm.py` in six modes (bf16 twice), `gemm.cu` at n = 1 024 and
//! 4 096, `err.py` at n = 1 024 and 4 096, `conv.py` and `prof.py`. Run on
//! the server: `tf32.rs`, the TF32 rounding model.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![tensor()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "tc-roof" => Box::new(Roof::new(spec)),
        "tc-path" => Box::new(Path::new(spec)),
        "tc-tf32" => Box::new(Tf32::new(spec)),
        "tc-plan" => Box::new(Plan::new(spec)),
        _ => return None,
    })
}

/// `info.py`, as run on laptopone.
const INFO_PY: &str = r###"import torch
print(torch.__version__, torch.version.cuda, "cuDNN", torch.backends.cudnn.version())
print(torch.cuda.get_device_name(), torch.cuda.get_device_capability())
print("matmul.allow_tf32", torch.backends.cuda.matmul.allow_tf32)
print("cudnn.allow_tf32", torch.backends.cudnn.allow_tf32)
print("float32_matmul_precision", torch.get_float32_matmul_precision())
for n in ("fp32_precision",):
    print("backends.fp32_precision", getattr(torch.backends, n, None))
    print("cuda.matmul.fp32_precision", getattr(torch.backends.cuda.matmul, n, None))
    print("cudnn.conv.fp32_precision", getattr(torch.backends.cudnn.conv, n, None))
print("allow_fp16_reduced_precision_reduction", torch.backends.cuda.matmul.allow_fp16_reduced_precision_reduction)
print("allow_bf16_reduced_precision_reduction", torch.backends.cuda.matmul.allow_bf16_reduced_precision_reduction)
print("cudnn.benchmark", torch.backends.cudnn.benchmark)
print("is_bf16_supported", torch.cuda.is_bf16_supported(), torch.cuda.is_bf16_supported(including_emulation=False))
torch.set_float32_matmul_precision("high")
print("after set_float32_matmul_precision('high'): allow_tf32", torch.backends.cuda.matmul.allow_tf32,
      "fp32_precision", getattr(torch.backends.cuda.matmul, "fp32_precision", None))"###;

/// `mm.py`, as run on laptopone.
const MM_PY: &str = r###"# mm.py: matrix products on the GPU in each precision, timed with CUDA events.
# python3 mm.py MODE   with MODE one of fp32, tf32, fp16, bf16, autocast, align
import sys, statistics, torch

mode = sys.argv[1]
dev = "cuda"
torch.backends.cuda.matmul.allow_tf32 = mode == "tf32"   # off unless asked for
print(torch.__version__, torch.cuda.get_device_name(), "mode", mode,
      "allow_tf32", torch.backends.cuda.matmul.allow_tf32,
      "precision", torch.get_float32_matmul_precision())

def tflops(n, dtype, auto, runs=7):
    a = torch.rand(n, n, device=dev)
    b = torch.rand(n, n, device=dev)
    if dtype is not None:
        a, b = a.to(dtype), b.to(dtype)
    reps = max(1, min(1000, int(4e10 / (2 * n**3))))   # each timed run about 2*n^3*reps FLOP
    def run():
        for _ in range(reps):
            if auto:
                with torch.autocast("cuda", dtype=torch.float16):
                    c = a @ b
            else:
                c = a @ b
        return c
    run()
    torch.cuda.synchronize()
    t0, t1 = torch.cuda.Event(enable_timing=True), torch.cuda.Event(enable_timing=True)
    rates = []
    for _ in range(runs):
        t0.record(); run(); t1.record(); t1.synchronize()
        rates.append(2 * n**3 * reps / (t0.elapsed_time(t1) / 1e3) / 1e12)
    return statistics.median(rates), min(rates), max(rates)

dtype = {"fp32": None, "tf32": None, "fp16": torch.float16, "bf16": torch.bfloat16,
         "autocast": None, "align": torch.float16}[mode]
sizes = [4088, 4092, 4095, 4096, 4097] if mode == "align" else [128, 256, 512, 1024, 2048, 4096, 8192]
for n in sizes:
    med, lo, hi = tflops(n, dtype, mode == "autocast")
    print(f"  n = {n:5d}  {med:6.2f} TFLOP/s (min {lo:.2f}, max {hi:.2f})")"###;

/// `err.py`, as run on laptopone.
const ERR_PY: &str = r###"# err.py: the largest relative error of a product on the GPU against float64 on the CPU.
import sys, torch
torch.manual_seed(0)
n = int(sys.argv[1])
a = torch.rand(n, n)            # float32, uniform on [0, 1): every exact entry is positive
b = torch.rand(n, n)
ref = a.double() @ b.double()   # the exact product of the float32 inputs, near enough

def rel(c, r=ref):
    return ((c.double().cpu() - r).abs() / r.abs()).max().item()

def tf32(x, nearest):          # keep 10 of float32's 23 stored mantissa bits
    i = x.view(torch.int32)
    if nearest:                # round to nearest, ties to even
        i = i + 0x0FFF + ((i >> 13) & 1)
    return (i & ~0x1FFF).view(torch.float32)

ga, gb = a.cuda(), b.cuda()
torch.backends.cuda.matmul.allow_tf32 = False
print(f"n = {n}, uniform [0, 1), largest relative error against float64:")
print(f"  float32 (allow_tf32 False)      {rel(ga @ gb):.2e}")
torch.backends.cuda.matmul.allow_tf32 = True
print(f"  float32 (allow_tf32 True)       {rel(ga @ gb):.2e}")
torch.backends.cuda.matmul.allow_tf32 = False
print(f"  float16 inputs, float16 out     {rel(ga.half() @ gb.half()):.2e}")
with torch.autocast("cuda", dtype=torch.float16):
    print(f"  autocast float16                {rel(ga @ gb):.2e}")
print(f"  bfloat16 inputs, bfloat16 out   {rel(ga.bfloat16() @ gb.bfloat16()):.2e}")
print("the inputs rounded, multiplied exactly in float64 on the CPU:")
print(f"  to float16                      {rel(a.half().double() @ b.half().double()):.2e}")
print(f"  to bfloat16                     {rel(a.bfloat16().double() @ b.bfloat16().double()):.2e}")
print(f"  to tf32, cut off                {rel(tf32(a, False).double() @ tf32(b, False).double()):.2e}")
print(f"  to tf32, rounded to nearest     {rel(tf32(a, True).double() @ tf32(b, True).double()):.2e}")
torch.backends.cuda.matmul.allow_tf32 = True
g = (ga @ gb).double().cpu()
for name, nearest in (("cut off", False), ("rounded", True)):
    r = tf32(a, nearest).double() @ tf32(b, nearest).double()
    print(f"  GPU tf32 product against tf32 inputs {name}: {rel(g, r):.2e}")"###;

/// `conv.py`, as run on laptopone.
const CONV_PY: &str = r###"# conv.py: one 3x3 convolution, 64 channels in and out, 32 images of 56 x 56, forward only.
import sys, statistics, torch
torch.backends.cudnn.benchmark = True
N, C, K, H = 32, 64, 64, 56
flop = 2 * N * K * C * 9 * H * H

def run(layout, auto, tf32=True, runs=7, reps=50):
    torch.backends.cudnn.allow_tf32 = tf32
    conv = torch.nn.Conv2d(C, K, 3, padding=1, bias=False).cuda()
    x = torch.rand(N, C, H, H, device="cuda")
    if layout == "channels_last":
        conv = conv.to(memory_format=torch.channels_last)
        x = x.to(memory_format=torch.channels_last)
    def go():
        with torch.no_grad(), torch.autocast("cuda", dtype=torch.float16, enabled=auto):
            for _ in range(reps):
                y = conv(x)
        return y
    for _ in range(3):
        y = go()
    torch.cuda.synchronize()
    t0, t1 = torch.cuda.Event(enable_timing=True), torch.cuda.Event(enable_timing=True)
    ms = []
    for _ in range(runs):
        t0.record(); go(); t1.record(); t1.synchronize()
        ms.append(t0.elapsed_time(t1) / reps)
    m = statistics.median(ms)
    print(f"  {layout:14s} {'autocast fp16' if auto else ('fp32, tf32 ' + ('on' if tf32 else 'off')):16s}"
          f" {m:6.3f} ms (min {min(ms):.3f}, max {max(ms):.3f})  {flop / m / 1e9:5.2f} TFLOP/s  out {y.dtype}, "
          f"{'channels_last' if y.is_contiguous(memory_format=torch.channels_last) else 'contiguous'}")

print(f"conv2d {C} -> {K}, 3x3, batch {N}, {H}x{H}; {flop / 1e9:.2f} GFLOP a call; cudnn.benchmark True")
for layout in ("contiguous", "channels_last"):
    run(layout, False, tf32=False)
    run(layout, False, tf32=True)
    run(layout, True)"###;

/// `prof.py`, as run on laptopone.
const PROF_PY: &str = r###"# prof.py: the names of the kernels that ran, from torch.profiler.
import torch
from torch.profiler import profile, ProfilerActivity

def kernels(label, fn):
    fn(); torch.cuda.synchronize()
    with profile(activities=[ProfilerActivity.CUDA]) as p:
        fn(); torch.cuda.synchronize()
    names = sorted({e.key for e in p.key_averages() if e.device_type.name == "CUDA"})
    print(label)
    for k in names:
        print("   ", k[:110])

a = torch.rand(4096, 4096, device="cuda")
b = torch.rand(4096, 4096, device="cuda")
torch.backends.cuda.matmul.allow_tf32 = False
kernels("float32, allow_tf32 False", lambda: a @ b)
torch.backends.cuda.matmul.allow_tf32 = True
kernels("float32, allow_tf32 True", lambda: a @ b)
torch.backends.cuda.matmul.allow_tf32 = False
h, g = a.half(), b.half()
kernels("float16", lambda: h @ g)
kernels("bfloat16", lambda: a.bfloat16() @ b.bfloat16())
h3 = torch.rand(4095, 4095, device="cuda").half()
kernels("float16, n = 4095", lambda: h3 @ h3)
def ac():
    with torch.autocast("cuda", dtype=torch.float16):
        return a @ b
kernels("autocast float16, float32 inputs", ac)
conv = torch.nn.Conv2d(64, 64, 3, padding=1, bias=False).cuda()
x = torch.rand(32, 64, 56, 56, device="cuda")
def cv(m, x):
    with torch.no_grad(), torch.autocast("cuda", dtype=torch.float16):
        return m(x)
kernels("conv2d under autocast, contiguous (NCHW)", lambda: cv(conv, x))
cl, xl = conv.to(memory_format=torch.channels_last), x.to(memory_format=torch.channels_last)
kernels("conv2d under autocast, channels_last (NHWC)", lambda: cv(cl, xl))"###;

/// `gemm.cu`, as run on laptopone.
const GEMM_CU: &str = r###"// gemm.cu: one n x n product through cuBLAS in several precisions, timed with events.
#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <vector>
#include <cublas_v2.h>
#include <cuda_bf16.h>
#include <cuda_fp16.h>
#include <cuda_runtime.h>

#define CHECK(call) do { cudaError_t e = (call); if (e != cudaSuccess) { \
    std::printf("%s: %s\n", #call, cudaGetErrorString(e)); std::exit(1); } } while (0)

__global__ void fill(float* f, __half* h, __nv_bfloat16* b, signed char* i8, size_t len)
{
    size_t i = blockIdx.x * size_t(blockDim.x) + threadIdx.x;
    if (i < len) {
        float v = float((i * 2654435761u) % 1000u) / 1000.0f;   // 0 to 0.999
        f[i] = v; h[i] = __float2half(v); b[i] = __float2bfloat16(v);
        i8[i] = (signed char)((i * 2654435761u) % 255u) - 127;
    }
}

int main(int argc, char** argv)
{
    int n = argc > 1 ? std::atoi(argv[1]) : 4096;
    size_t len = size_t(n) * n;
    float *f, *fc; __half *h, *hc; __nv_bfloat16 *b, *bc; signed char* i8; int* ic;
    CHECK(cudaMalloc(&f, len * 4)); CHECK(cudaMalloc(&fc, len * 4));
    CHECK(cudaMalloc(&h, len * 2)); CHECK(cudaMalloc(&hc, len * 2));
    CHECK(cudaMalloc(&b, len * 2)); CHECK(cudaMalloc(&bc, len * 2));
    CHECK(cudaMalloc(&i8, len)); CHECK(cudaMalloc(&ic, len * 4));
    fill<<<(len + 255) / 256, 256>>>(f, h, b, i8, len);
    CHECK(cudaDeviceSynchronize());
    cublasHandle_t handle;
    cublasCreate(&handle);
    cudaEvent_t t0, t1;
    cudaEventCreate(&t0); cudaEventCreate(&t1);
    float one = 1.0f, zero = 0.0f; __half hone = __float2half(1.0f), hzero = __float2half(0.0f);
    int ione = 1, izero = 0;

    struct Case { const char* name; cudaDataType ab; cudaDataType c; cublasComputeType_t ct;
                  void* A; void* C; const void* alpha; const void* beta; cublasOperation_t ta; };
    Case cases[] = {
        {"fp32 in, fp32 out, COMPUTE_32F          ", CUDA_R_32F, CUDA_R_32F, CUBLAS_COMPUTE_32F, f, fc, &one, &zero, CUBLAS_OP_N},
        {"fp32 in, fp32 out, COMPUTE_32F_FAST_TF32", CUDA_R_32F, CUDA_R_32F, CUBLAS_COMPUTE_32F_FAST_TF32, f, fc, &one, &zero, CUBLAS_OP_N},
        {"fp16 in, fp32 out, COMPUTE_32F          ", CUDA_R_16F, CUDA_R_32F, CUBLAS_COMPUTE_32F, h, fc, &one, &zero, CUBLAS_OP_N},
        {"fp16 in, fp16 out, COMPUTE_32F          ", CUDA_R_16F, CUDA_R_16F, CUBLAS_COMPUTE_32F, h, hc, &one, &zero, CUBLAS_OP_N},
        {"fp16 in, fp16 out, COMPUTE_16F          ", CUDA_R_16F, CUDA_R_16F, CUBLAS_COMPUTE_16F, h, hc, &hone, &hzero, CUBLAS_OP_N},
        {"bf16 in, bf16 out, COMPUTE_32F          ", CUDA_R_16BF, CUDA_R_16BF, CUBLAS_COMPUTE_32F, b, bc, &one, &zero, CUBLAS_OP_N},
        {"int8 in, int32 out, COMPUTE_32I, A^T    ", CUDA_R_8I, CUDA_R_32I, CUBLAS_COMPUTE_32I, i8, ic, &ione, &izero, CUBLAS_OP_T},
    };
    std::printf("n = %d; median of 9 after one warm-up, min and max; T(FL)OP/s = 2 n^3 / time\n", n);
    for (const Case& c : cases) {
        auto go = [&] { return cublasGemmEx(handle, c.ta, CUBLAS_OP_N, n, n, n, c.alpha, c.A, c.ab, n,
                                            c.A, c.ab, n, c.beta, c.C, c.c, n, c.ct, CUBLAS_GEMM_DEFAULT); };
        cublasStatus_t s = go();
        CHECK(cudaDeviceSynchronize());
        if (s != CUBLAS_STATUS_SUCCESS) { std::printf("  %s  status %d\n", c.name, int(s)); continue; }
        std::vector<float> t;
        for (int r = 0; r < 9; ++r) {
            cudaEventRecord(t0); go(); cudaEventRecord(t1); cudaEventSynchronize(t1);
            float ms; cudaEventElapsedTime(&ms, t0, t1); t.push_back(ms);
        }
        std::sort(t.begin(), t.end());
        double flop = 2.0 * n * double(n) * n;
        std::printf("  %s %8.3f ms (min %.3f, max %.3f)  %6.2f T/s\n", c.name, t[4], t[0], t[8],
                    flop / t[4] / 1e9);
    }
    CHECK(cudaGetLastError());
    return 0;
}"###;

/// `tf32.rs`, as run on the server.
const TF32_RS: &str = r###"/// `x` with only the top 10 of its 23 stored mantissa bits: TF32's precision.
/// `nearest` rounds to the nearest such number, ties to even; otherwise the
/// low 13 bits are cut off. (Normal, finite inputs only.)
fn tf32(x: f32, nearest: bool) -> f32 {
    let mut bits = x.to_bits();
    if nearest {
        bits += 0x0FFF + ((bits >> 13) & 1);
    }
    f32::from_bits(bits & !0x1FFF)
}

/// C = A B for n x n row-major matrices, inputs passed through `round`, each
/// product and sum in f32 (a model of a unit that multiplies rounded inputs
/// and accumulates in single precision).
fn product(a: &[f32], b: &[f32], n: usize, round: impl Fn(f32) -> f32) -> Vec<f32> {
    let (a, b): (Vec<f32>, Vec<f32>) = (a.iter().map(|&x| round(x)).collect(), b.iter().map(|&x| round(x)).collect());
    let mut c = vec![0.0f32; n * n];
    for i in 0..n {
        for k in 0..n {
            let aik = a[i * n + k];
            for j in 0..n {
                c[i * n + j] += aik * b[k * n + j];
            }
        }
    }
    c
}

fn main() {
    let mut state = 42u64; // a fixed generator: the same numbers on every run
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 40) as f32 / (1u64 << 24) as f32 // uniform on [0, 1), 24 bits
    };
    for n in [64usize, 256, 1024] {
        let a: Vec<f32> = (0..n * n).map(|_| next()).collect();
        let b: Vec<f32> = (0..n * n).map(|_| next()).collect();
        let mut exact = vec![0.0f64; n * n];
        for i in 0..n {
            for k in 0..n {
                let aik = f64::from(a[i * n + k]);
                for j in 0..n {
                    exact[i * n + j] += aik * f64::from(b[k * n + j]);
                }
            }
        }
        let worst = |c: &[f32]| {
            c.iter().zip(&exact).map(|(&c, &e)| ((f64::from(c) - e) / e).abs()).fold(0.0, f64::max)
        };
        println!(
            "n = {n:4}: largest relative error against f64: f32 {:.2e}, tf32 rounded {:.2e}, tf32 cut {:.2e}",
            worst(&product(&a, &b, n, |x| x)),
            worst(&product(&a, &b, n, |x| tf32(x, true))),
            worst(&product(&a, &b, n, |x| tf32(x, false))),
        );
    }
}"###;

/// The part of `gemm.cu` the text shows: the cases and the call.
const GEMM_CALL: &str = r###"        {"fp16 in, fp32 out, COMPUTE_32F          ", CUDA_R_16F, CUDA_R_32F, CUBLAS_COMPUTE_32F, h, fc, &one, &zero, CUBLAS_OP_N},
        {"fp16 in, fp16 out, COMPUTE_32F          ", CUDA_R_16F, CUDA_R_16F, CUBLAS_COMPUTE_32F, h, hc, &one, &zero, CUBLAS_OP_N},
        {"fp16 in, fp16 out, COMPUTE_16F          ", CUDA_R_16F, CUDA_R_16F, CUBLAS_COMPUTE_16F, h, hc, &hone, &hzero, CUBLAS_OP_N},"###;

/// `python3 info.py` on laptopone.
const RUN_INFO: &str = r###"2.15.0+cu132 13.2 cuDNN 92600
NVIDIA GeForce RTX 3050 Ti Laptop GPU (8, 6)
matmul.allow_tf32 False
cudnn.allow_tf32 True
float32_matmul_precision highest
backends.fp32_precision none
cuda.matmul.fp32_precision none
cudnn.conv.fp32_precision tf32
allow_fp16_reduced_precision_reduction True
allow_bf16_reduced_precision_reduction True
cudnn.benchmark False
is_bf16_supported True True
after set_float32_matmul_precision('high'): allow_tf32 True fp32_precision tf32"###;

/// `python3 mm.py fp32` on laptopone.
const RUN_FP32: &str = r###"2.15.0+cu132 NVIDIA GeForce RTX 3050 Ti Laptop GPU mode fp32 allow_tf32 False precision highest
  n =   128    0.42 TFLOP/s (min 0.42, max 0.42)
  n =   256    1.69 TFLOP/s (min 1.69, max 1.70)
  n =   512    3.41 TFLOP/s (min 3.37, max 3.61)
  n =  1024    4.00 TFLOP/s (min 3.93, max 4.28)
  n =  2048    4.24 TFLOP/s (min 4.15, max 4.29)
  n =  4096    4.08 TFLOP/s (min 4.00, max 4.22)
  n =  8192    4.29 TFLOP/s (min 4.11, max 4.40)"###;

/// `python3 mm.py tf32` on laptopone.
const RUN_TF32: &str = r###"2.15.0+cu132 NVIDIA GeForce RTX 3050 Ti Laptop GPU mode tf32 allow_tf32 True precision high
  n =   128    0.39 TFLOP/s (min 0.39, max 0.40)
  n =   256    3.12 TFLOP/s (min 3.11, max 3.13)
  n =   512    6.53 TFLOP/s (min 6.04, max 6.58)
  n =  1024    6.69 TFLOP/s (min 6.61, max 6.77)
  n =  2048    8.14 TFLOP/s (min 8.00, max 8.31)
  n =  4096    8.22 TFLOP/s (min 8.07, max 8.32)
  n =  8192    8.10 TFLOP/s (min 7.60, max 8.17)"###;

/// `python3 mm.py fp16` on laptopone.
const RUN_FP16: &str = r###"2.15.0+cu132 NVIDIA GeForce RTX 3050 Ti Laptop GPU mode fp16 allow_tf32 False precision highest
  n =   128    0.37 TFLOP/s (min 0.37, max 0.38)
  n =   256    3.11 TFLOP/s (min 3.08, max 3.13)
  n =   512    7.12 TFLOP/s (min 7.12, max 7.15)
  n =  1024   12.68 TFLOP/s (min 12.63, max 12.71)
  n =  2048   15.13 TFLOP/s (min 15.07, max 15.18)
  n =  4096   16.62 TFLOP/s (min 16.48, max 16.73)
  n =  8192   16.07 TFLOP/s (min 15.83, max 16.76)"###;

/// `python3 mm.py bf16` on laptopone, the second run (the first had another
/// process on the GPU).
const RUN_BF16: &str = r###"2.15.0+cu132 NVIDIA GeForce RTX 3050 Ti Laptop GPU mode bf16 allow_tf32 False precision highest
  n =   128    0.38 TFLOP/s (min 0.38, max 0.38)
  n =   256    3.10 TFLOP/s (min 3.09, max 3.12)
  n =   512    9.79 TFLOP/s (min 9.78, max 9.81)
  n =  1024   12.54 TFLOP/s (min 12.50, max 12.56)
  n =  2048   13.33 TFLOP/s (min 13.31, max 13.34)
  n =  4096   14.66 TFLOP/s (min 14.66, max 16.60)
  n =  8192   16.50 TFLOP/s (min 16.13, max 16.84)"###;

/// `python3 mm.py autocast` on laptopone.
const RUN_AUTO: &str = r###"2.15.0+cu132 NVIDIA GeForce RTX 3050 Ti Laptop GPU mode autocast allow_tf32 False precision highest
  n =   128    0.11 TFLOP/s (min 0.11, max 0.11)
  n =   256    0.90 TFLOP/s (min 0.90, max 0.90)
  n =   512    4.18 TFLOP/s (min 4.17, max 4.19)
  n =  1024    8.14 TFLOP/s (min 8.11, max 8.14)
  n =  2048   10.99 TFLOP/s (min 10.88, max 11.00)
  n =  4096   14.67 TFLOP/s (min 14.65, max 14.71)
  n =  8192   15.34 TFLOP/s (min 15.06, max 15.61)"###;

/// `python3 mm.py align` on laptopone.
const RUN_ALIGN: &str = r###"2.15.0+cu132 NVIDIA GeForce RTX 3050 Ti Laptop GPU mode align allow_tf32 False precision highest
  n =  4088   14.58 TFLOP/s (min 14.49, max 14.60)
  n =  4092   14.58 TFLOP/s (min 14.50, max 14.61)
  n =  4095   12.87 TFLOP/s (min 12.21, max 12.97)
  n =  4096   15.98 TFLOP/s (min 15.61, max 16.25)
  n =  4097   11.89 TFLOP/s (min 11.76, max 14.28)"###;

/// `./gemm 1024` and `./gemm 4096` on laptopone.
const RUN_GEMM: &str = r###"n = 1024; median of 9 after one warm-up, min and max; T(FL)OP/s = 2 n^3 / time
  fp32 in, fp32 out, COMPUTE_32F              0.398 ms (min 0.397, max 0.407)    5.39 T/s
  fp32 in, fp32 out, COMPUTE_32F_FAST_TF32    0.293 ms (min 0.291, max 0.336)    7.34 T/s
  fp16 in, fp32 out, COMPUTE_32F              0.162 ms (min 0.160, max 0.182)   13.27 T/s
  fp16 in, fp16 out, COMPUTE_32F              0.151 ms (min 0.150, max 0.188)   14.27 T/s
  fp16 in, fp16 out, COMPUTE_16F              0.096 ms (min 0.095, max 0.117)   22.31 T/s
  bf16 in, bf16 out, COMPUTE_32F              0.137 ms (min 0.136, max 0.146)   15.67 T/s
  int8 in, int32 out, COMPUTE_32I, A^T        0.073 ms (min 0.072, max 0.108)   29.60 T/s
n = 4096; median of 9 after one warm-up, min and max; T(FL)OP/s = 2 n^3 / time
  fp32 in, fp32 out, COMPUTE_32F             34.310 ms (min 32.639, max 34.446)    4.01 T/s
  fp32 in, fp32 out, COMPUTE_32F_FAST_TF32   17.063 ms (min 16.712, max 20.105)    8.05 T/s
  fp16 in, fp32 out, COMPUTE_32F              8.861 ms (min 7.304, max 9.050)   15.51 T/s
  fp16 in, fp16 out, COMPUTE_32F              8.361 ms (min 7.574, max 8.438)   16.44 T/s
  fp16 in, fp16 out, COMPUTE_16F              4.214 ms (min 4.181, max 5.634)   32.62 T/s
  bf16 in, bf16 out, COMPUTE_32F              8.163 ms (min 7.128, max 8.271)   16.84 T/s
  int8 in, int32 out, COMPUTE_32I, A^T        2.424 ms (min 2.377, max 2.778)   56.70 T/s"###;

/// `python3 err.py 1024` on laptopone.
const RUN_ERR: &str = r###"n = 1024, uniform [0, 1), largest relative error against float64:
  float32 (allow_tf32 False)      1.10e-06
  float32 (allow_tf32 True)       6.64e-05
  float16 inputs, float16 out     5.33e-04
  autocast float16                5.33e-04
  bfloat16 inputs, bfloat16 out   5.99e-03
the inputs rounded, multiplied exactly in float64 on the CPU:
  to float16                      5.66e-05
  to bfloat16                     4.33e-04
  to tf32, cut off                7.06e-04
  to tf32, rounded to nearest     5.66e-05
  GPU tf32 product against tf32 inputs cut off: 7.31e-04
  GPU tf32 product against tf32 inputs rounded: 1.43e-05"###;

/// `python3 err.py 4096` on laptopone: the first block.
const RUN_ERR4096: &str = r###"n = 4096, uniform [0, 1), largest relative error against float64:
  float32 (allow_tf32 False)      1.26e-06
  float32 (allow_tf32 True)       7.97e-05
  float16 inputs, float16 out     5.54e-04
  autocast float16                5.54e-04
  bfloat16 inputs, bfloat16 out   4.10e-03"###;

/// `./tf32` on the server.
const RUN_TF32_RS: &str = r###"n =   64: largest relative error against f64: f32 4.10e-7, tf32 rounded 1.57e-4, tf32 cut 8.11e-4
n =  256: largest relative error against f64: f32 9.41e-7, tf32 rounded 8.64e-5, tf32 cut 7.52e-4
n = 1024: largest relative error against f64: f32 2.04e-6, tf32 rounded 5.16e-5, tf32 cut 7.09e-4"###;

/// `python3 conv.py` on laptopone.
const RUN_CONV: &str = r###"conv2d 64 -> 64, 3x3, batch 32, 56x56; 7.40 GFLOP a call; cudnn.benchmark True
  contiguous     fp32, tf32 off    1.548 ms (min 1.546, max 1.551)   4.78 TFLOP/s  out torch.float32, contiguous
  contiguous     fp32, tf32 on     1.558 ms (min 1.549, max 1.565)   4.75 TFLOP/s  out torch.float32, contiguous
  contiguous     autocast fp16     1.009 ms (min 1.008, max 1.013)   7.33 TFLOP/s  out torch.float16, contiguous
  channels_last  fp32, tf32 off    2.083 ms (min 2.052, max 2.156)   3.55 TFLOP/s  out torch.float32, channels_last
  channels_last  fp32, tf32 on     1.329 ms (min 1.328, max 1.333)   5.57 TFLOP/s  out torch.float32, channels_last
  channels_last  autocast fp16     0.718 ms (min 0.718, max 0.723)  10.30 TFLOP/s  out torch.float16, channels_last"###;

/// `python3 prof.py` on laptopone, the profiler's own start and stop lines
/// left out (the script cuts each name at 110 characters).
const RUN_PROF: &str = r###"float32, allow_tf32 False
    Memset (Device)
    ampere_sgemm_128x64_nn
float32, allow_tf32 True
    void cutlass::Kernel2<cutlass_80_tensorop_s1688gemm_128x256_16x3_nn_align4>(cutlass_80_tensorop_s1688gemm_128x
float16
    void cutlass::Kernel2<cutlass_80_tensorop_f16_s16816gemm_relu_f16_256x128_32x3_nn_align8>(cutlass_80_tensorop_
bfloat16
    ampere_bf16_s16816gemm_bf16_256x128_ldg8_f2f_stages_32x3_nn
    void at::native::vectorized_elementwise_kernel<4, at::native::converting_copy_kernel_cuda<float, c10::BFloat16
float16, n = 4095
    void cutlass::Kernel2<cutlass_75_tensorop_f16_s1688gemm_f16_256x128_nn_align1>(cutlass_75_tensorop_f16_s1688ge
autocast float16, float32 inputs
    void at::native::vectorized_elementwise_kernel<4, at::native::converting_copy_kernel_cuda<float, c10::Half>(at
    void cutlass::Kernel2<cutlass_80_tensorop_f16_s16816gemm_relu_f16_256x128_32x3_nn_align8>(cutlass_80_tensorop_
conv2d under autocast, contiguous (NCHW)
    sm86_xmma_fprop_implicit_gemm_f16f16_f16f32_f32_nhwckrsc_nhwc_tilesize128x64x32_stage4_warpsize2x2x1_g1_tensor
    void at::native::vectorized_elementwise_kernel<4, at::native::converting_copy_kernel_cuda<float, c10::Half>(at
    void cudnn::engines_precompiled::nchwToNhwcKernel<__half, __half, float, false, true, (cudnnKernelDataType_t)0
    void cudnn::engines_precompiled::nhwcToNchwKernel<__half, __half, float, true, false, (cudnnKernelDataType_t)0
conv2d under autocast, channels_last (NHWC)
    void at::native::vectorized_elementwise_kernel<4, at::native::converting_copy_kernel_cuda<float, c10::Half>(at
    void cutlass__5x_cudnn::Kernel<cutlass_tensorop_f16_s16816fprop_optimized_f16_128x64_32x6_nhwc_align8>(cutlass"###;

/// laptopone's bandwidth by the Best Practices Guide's formula, as *Coalescing,
/// occupancy and other reasons a kernel is slow* computed it, in GB/s.
const LAPTOP_BW: f64 = 192.0;
/// That lesson's model of laptopone's FP32 peak on the CUDA cores, GFLOP/s.
const FP32_PEAK: f64 = 8680.0;
/// The SMs laptopone's device reports.
const SMS: f64 = 20.0;
/// The top of the boost range on NVIDIA's laptops page, GHz.
const BOOST_GHZ: f64 = 1.695;
/// Dense FP16 multiply-adds a clock for one GA10x SM: 4 Tensor Cores of 128
/// (the GA102 whitepaper's Table 6).
const SM_FMA: f64 = 512.0;

/// The model's FP16 tensor peak with FP16 accumulation, GFLOP/s.
fn tensor16() -> f64 {
    SMS * SM_FMA * 2.0 * BOOST_GHZ
}

/// The model's FP16 tensor peak with FP32 accumulation, half the FP16 rate as
/// in the whitepaper's GeForce RTX 3080 column, rounded to 10 GFLOP/s.
fn tensor_peak() -> f64 {
    (tensor16() / 2.0 / 10.0).round() * 10.0
}

/// The GEMV of the bound question: n.
const GEMV_N: f64 = 4096.0;
/// The batch of the activation question.
const ACT_BATCH: u32 = 64;

#[allow(clippy::too_many_lines)]
fn tensor() -> Lesson {
    let t16 = tensor16();
    let tpk = tensor_peak();
    let gemv_us = (GEMV_N * GEMV_N * 2.0 + 2.0 * GEMV_N * 2.0) / LAPTOP_BW / 1e3;
    let gemv32_us = (GEMV_N * GEMV_N * 4.0 + 2.0 * GEMV_N * 4.0) / LAPTOP_BW / 1e3;
    let (b32, b16) = Plan::sample_bytes();
    let act = f64::from(ACT_BATCH) * b16 as f64;
    let cast_us = 12.0 * 1024.0 * 1024.0 / LAPTOP_BW / 1e3;
    let fp16_us = 2.0 * 1024f64.powi(3) / 12.68e12 * 1e6;
    let predicted = 2.0 * 1024f64.powi(3) / ((cast_us + fp16_us) / 1e6) / 1e12;
    Lesson::new("gpus", "tensor", "Mixed precision and tensor cores", 30)
    .summary("Say what a tensor core is and which precisions each GPU generation gives it, from NVIDIA's own pages; reach it from cuBLAS, autocast or TF32 and check that you did; predict from the roofline when halving the bytes pays and when a faster unit does not; meet the documented shape conditions; bound the error of TF32 and half precision; and read laptopone's measured rates in every precision.")
    .text(
        r#"
**Beside the CUDA cores.** *Coalescing, occupancy and other reasons a kernel is slow* measured laptopone's arithmetic: 8.0 TFLOP/s in `float` from a kernel of dependent multiply-adds, 132 GFLOP/s in `double`. Its matrix products reached 0.14 to 0.76 TFLOP/s as your own kernels and 5.3 TFLOP/s through cuBLAS's `cublasSgemm`, at n = 1 024. This lesson is about the other units on the same chip, the **tensor cores**, which multiply small matrices instead of single numbers, and about the precisions they need.

*Mixed precision and gradient accumulation* in the training course gave the numerics: what half precision and bfloat16 can hold, why the weights stay in fp32, the gradient scaler, and autocast's lists. None of that is repeated here. This lesson is the hardware under it: what the unit is, as NVIDIA documents it; how code reaches it and how you check that it did; what it buys on laptopone, measured, and what it cannot buy for a kernel that waits on memory; and what it does to the answer.

Every number for laptopone was run for this lesson on that machine (RTX 3050 Ti Laptop GPU, CUDA 13.2 Update 2, cuBLAS 13.4.1, PyTorch 2.15.0, mains power, GPU temperature between 37 and 63 °C, no compile running, the course's GPU lock held). Each rate is the median of seven or nine runs after a warm-up, with the slowest and fastest beside it.
"#,
    )
    .text(
        r#"
**What a tensor core is, in NVIDIA's words.** The CUDA Programming Guide v13.2, section 5.4.11, *Warp Matrix Functions*: "C++ warp matrix operations leverage Tensor Cores to accelerate matrix problems of the form `D=A*B+C`. These operations are supported on mixed-precision floating point data for devices of compute capability 7.0 or higher." One instruction is a warp's: all 32 threads hold pieces of small matrices A, B and C, and together they multiply and add. The Ampere Tuning Guide v13.2 (1.4.1.5, *Improved Tensor Core Operations*) gives the shapes of the hardware's own instructions, m × n × k: on Ampere 16 × 8 × 8 and 16 × 8 × 16 for FP16 and BF16 inputs, 16 × 8 × 4 for TF32 (the warp matrix functions work on larger tiles, such as 16 × 16 × 16).

What each generation takes, from the same table and the GA102 whitepaper:

- **Volta** (7.0): FP16 inputs, "FP16/FP32" accumulator.
- **Turing** (7.5): adds 8-bit and 4-bit integers ("INT8, INT4 and binary 1-bit precisions added in the Turing Tensor Core", whitepaper), int32 accumulator.
- **Ampere** (8.0 and 8.6): adds "TF32 and BF16 data types". BF16 "only supports FP32 as accumulator", TF32 accumulates in FP32. The A100 (8.0) also has FP64 tensor cores (the tuning guide's DMMA row), but "GA10x GPUs do not include Tensor Core acceleration for double-precision (FP64) operations, as provided in A100."

The whitepaper's Table 6 counts the unit. A GA10x SM (its example is the RTX 3080) has 4 tensor cores of 128 dense FP16 multiply-adds each, 512 an SM; an A100 SM has 4 of 256. Read as a clock's work, 68 SMs × 512 × 2 FLOP × 1.71 GHz = 119 TFLOPS, the whitepaper's own "Peak FP16 Tensor TFLOPS with FP16 Accumulate" for the RTX 3080 (Table 2). laptopone's GPU is not in the whitepaper; NVIDIA's laptops page gives it 2 560 CUDA cores, 1 035 to 1 695 MHz and 4 GB, and nothing about its tensor cores. Its device reports 20 SMs and compute capability 8.6, so this lesson takes the GA10x SM of Table 6 as a model for it, and measures.
"#,
    )
    .multi(
        "whichtc",
        "By the documentation above, which of these products can run on tensor cores at all? Choose all that can.",
        &[
            "A `float16` product on laptopone (compute capability 8.6)",
            "A `bfloat16` product on a Turing GPU (compute capability 7.5)",
            "A `float64` product on laptopone",
            "A `float64` product on an A100 (compute capability 8.0)",
            "An `int8` product with int32 sums on laptopone",
            "A `float16` product on laptoptwo's MX150 (compute capability 6.1)",
        ],
        &[0, 3, 4],
        "FP16 has had tensor cores since 7.0; INT8 since Turing, and Ampere keeps it (the tuning guide's IMMA row); FP64 only on the A100, whose tuning-guide row is DMMA; the whitepaper says the GA10x chips have none, and laptopone's GPU, not named there but of the same compute capability 8.6, ran `double` at about the CUDA cores' 1:64 rate (60 to 1 measured) in *Coalescing, occupancy and other reasons a kernel is slow*. BF16 arrived with Ampere: Turing's 16-bit row lists FP16 only. The MX150 is Pascal, 6.1, below the 7.0 where tensor cores begin (cuBLAS 2.1.11: \"Tensor cores were first introduced with Volta GPUs (compute capability 7.0 and above)\").\n\nThe tempting mistake is the FP64 on laptopone: the A100 has it, and both are \"Ampere\". The generation's name is not enough; the chip is.",
    )
    .hint("Go generation by generation: what did Volta, Turing and Ampere each add, and which Ampere chip has FP64 tensor cores?")
    .text(&format!(
        r#"
**How code reaches them.** Not from ordinary arithmetic: a kernel of `a * b + c` on `float`s or `__half`s runs on the CUDA cores, however many you write. (For those the Best Practices Guide v13.2, 12.1, recommends "the `half2` datatype" and intrinsics such as `__hfma2` "to do two operations in a single instruction".) The tensor cores are reached in four ways:

1. **By hand**, through the warp matrix functions of section 5.4.11, in the namespace `nvcuda::wmma`: `fill_fragment`, `load_matrix_sync`, `mma_sync`, `store_matrix_sync`, each "called by all threads in the warp". This course leaves them to the libraries.
2. **cuBLAS and cuDNN**, which choose tensor-core kernels when the types allow. cuBLAS 13.2 (2.1.11): "the library may automatically make use of Tensor Core capabilities wherever possible", unless "explicitly disabled by selecting pedantic compute modes". In `cublasGemmEx` the inputs' type and the **compute type** decide: `CUBLAS_COMPUTE_32F` is single-precision accumulation, `CUBLAS_COMPUTE_16F` half (2.2.11), and `CUBLAS_COMPUTE_32F_FAST_TF32` "Allows the library to use Tensor Cores with TF32 compute for 32-bit floating point input and output matrices."
3. **autocast**, which runs the operations on its float16 list (`matmul`, `linear`, the convolutions) in half precision, so that the library sees half inputs.
4. **TF32 for float32 code**: your `float32` tensors stay `float32`, and the library is allowed to round them to TF32 inside the product. In PyTorch 2.15 that is a flag, and its default is off for products and on for convolutions. The note "CUDA semantics" (2.15): `torch.backends.cuda.matmul.allow_tf32` "defaults to False in PyTorch 1.12 and later", `torch.backends.cudnn.allow_tf32` "defaults to True". `torch.set_float32_matmul_precision` says the same in words: "highest" (the default) uses "the float32 datatype (24 mantissa bits with 23 bits explicitly stored)", "high" allows "the TensorFloat32 datatype (10 mantissa bits explicitly stored)", "medium" bfloat16. Since 2.9 there are finer settings, `torch.backends.cuda.matmul.fp32_precision` and `torch.backends.cudnn.conv.fp32_precision` ("can be set to `ieee` or `tf32`"); the note says `allow_tf32` "is going to be deprecated" and "we do not support to use mix of old and new settings".

What laptopone's PyTorch reports (`info.py`, in the task at the end):

```
{RUN_INFO}
```

So an fp32 product in PyTorch 2.15 runs without TF32 unless you ask (the flag "defaults to True in PyTorch 1.7 to PyTorch 1.11, and False in PyTorch 1.12 and later", so older posts may say otherwise), a convolution with it, and `set_float32_matmul_precision("high")` turns on the product's flag. The card says it supports bfloat16, without emulation.
"#
    ))
    .text(&format!(
        r#"
**What laptopone measured, through PyTorch.** `mm.py` multiplies two n × n tensors of uniform random numbers in a loop, timed with CUDA events, in each precision: fp32 with the TF32 flag off and on, fp16 and bf16 tensors, and fp32 tensors under `torch.autocast(dtype=torch.float16)`.

```
{RUN_FP32}
{RUN_TF32}
{RUN_FP16}
{RUN_BF16}
{RUN_AUTO}
```

Read it against the expectation that tensor cores are always faster:

- **No gain at small sizes.** At n = 128 every precision runs at about 0.4 TFLOP/s: a product of 4 MFLOP takes the GPU microseconds, and the loop's launches from Python are the time: 4.2 MFLOP at 0.4 TFLOP/s is about 10 µs a product, the pace at which Python issues them, not the GPU's. From n = 256 the precisions separate, and they reach their plateau at 2 048 to 4 096.
- **fp16 and bf16: about 16 TFLOP/s**, four times fp32's 4.1 to 4.3 TFLOP/s. (bf16 ran twice; the first run had another process on the GPU and is not shown. Their medians at n = 2 048 and 4 096 differ by up to 17% (the first run is not shown), so read bf16's plateau as about 13 to 17.)
- **TF32: 8.1 to 8.2 TFLOP/s**, twice PyTorch's fp32 product, but no more than the 8.0 TFLOP/s laptopone's CUDA cores reached in the multiply-add kernel of *Coalescing, occupancy and other reasons a kernel is slow*. On this GPU TF32 is not faster than the CUDA cores' peak; it is faster than the fp32 product kernel cuBLAS chose.
- **autocast is slower than fp16 tensors**, most at small n: here `a` and `b` are fp32, and every call casts both (the profiler shows a `converting_copy_kernel` before the product). Read 4 and write 2 bytes an element, twice: 12 × 1 024² bytes at 192 GB/s is at least {cast:.1} µs, beside {fp16:.0} µs for the fp16 product. Together they predict {predicted:.1} TFLOP/s at n = 1 024; measured, 8.1. In a model the weights' copies are cached for the region (the training lesson's `cache_enabled`); the activations are cast where they arrive.

**cuBLAS directly.** `gemm.cu` calls `cublasGemmEx` for one product in seven combinations of input type, output type and compute type; the cases differ only in a table row:

```cpp
{GEMM_CALL}
```

```
{RUN_GEMM}
```

At n = 4 096: fp32 4.0, TF32 8.0, fp16 with fp32 accumulation 16.4, fp16 with fp16 accumulation 32.6, bf16 16.8, int8 57 TOPS. And at n = 1 024 plain fp32 ran at 5.4, the 5.3 of that lesson, while at 4 096 it ran at 4.0; this lesson did not find out why.

The ratios are the whitepaper's. Its RTX 3080 column (Table 2): "Peak FP16 Tensor TFLOPS with FP16 Accumulate" 119, "with FP32 Accumulate" 59.5, BF16 59.5, TF32 29.8, INT8 238, and "Peak FP32 TFLOPS (non-Tensor)" 29.8. So on a GeForce GA10x, FP32 accumulation runs at half the FP16 rate and TF32 at the CUDA cores' FP32 rate. (The RTX A6000 in Table 3 lists FP16 at 154.8 with either accumulator: the halving is the GeForce card's.) laptopone measured 32.6 : 16.4 : 8.0 : 57, the same 4 : 2 : 1, and 7 for int8 where the whitepaper has 8. As a model of its peaks, Table 6's 512 multiply-adds an SM × 20 SMs × 2 FLOP × 1.695 GHz = {t16} GFLOP/s with FP16 accumulation and {tpk} with FP32; measured, 94% and 95% of them.
"#,
        cast = cast_us,
        fp16 = fp16_us,
        predicted = predicted,
        t16 = grouped(t16.round() as u128),
        tpk = grouped(tpk as u128),
    ))
    .figure(
        fig("tc-roof"),
        &format!(
            "A model: the roofline of *The roofline: compute bound or memory bound* for laptopone, with two arithmetic ceilings. The memory roof is 192 GB/s (the figure of *Coalescing, occupancy and other reasons a kernel is slow*, by the Best Practices Guide's formula). The CUDA-core ceiling starts at that lesson's model of 8 680 GFLOP/s, and it also serves half-precision arithmetic outside the tensor cores (the whitepaper's RTX 3080 has the same \"Peak FP16 TFLOPS (non-Tensor)\" as FP32). The tensor-core ceiling starts at {} GFLOP/s, FP16 with FP32 accumulation by the model above. Pick a kernel: SAXPY on 2²⁴ elements, a matrix-vector product (GEMV) and matrix products (GEMM) of n = 256 and 4 096. Half precision halves each kernel's bytes; its products go to the tensor-core ceiling, everything else to the CUDA cores. The time is a bound, the larger of FLOP ÷ ceiling and bytes ÷ bandwidth.",
            grouped(tpk as u128)
        ),
    )
    .goal(
        "bytes2x",
        "Find a kernel that runs twice as fast in half precision for one reason only: it moves half the bytes.",
        fig("tc-roof"),
        "half=1&gain=2&bound=memory",
        &format!(
            "SAXPY, the GEMV, or the GEMM of n = 256. SAXPY reads and writes 12 bytes an element in fp32 and 6 in half; its 2 FLOP are nothing against either ceiling; so its bound halves, from 1.05 ms to 0.52 ms, and the tensor cores play no part: it has no product. The GEMV reads its 4 096 × 4 096 matrix once, 0.5 FLOP a byte in fp32, 1 in half, far left of any ridge: {} µs becomes {} µs. The small GEMM sits near the ridge in both precisions and stays memory bound.\n\nThe large GEMM also gains 2, but under the arithmetic ceiling: that gain is the tensor cores', and it would change if the tensor ceiling moved. Measured, the large product gained 4, not 2: cuBLAS's fp32 product ran at 4.0 TFLOP/s, half the CUDA-core ceiling, so a ratio of bounds is not a limit on the gain. A kernel at the memory roof gains exactly the ratio of its bytes, and nothing else.",
            tidy(gemv32_us, 0),
            tidy(gemv_us, 0)
        ),
    )
    .hint("Switch half precision on for each kernel and read which limit binds.")
    .goal(
        "noceiling",
        "Now take a matrix product in half precision and raise the tensor-core ceiling, say to the 34 710 GFLOP/s of FP16 accumulation. Find a product whose bound does not move at all.",
        fig("tc-roof"),
        "half=1&product=1&tensorup=1&bound=memory",
        "The GEMV, or the GEMM of n = 256: both are under the slanted memory roof in half precision, so a higher flat ceiling above them changes nothing. The GEMV does 1 FLOP a byte; the ridge with the tensor ceiling at 17 360 is 17 360 ÷ 192 ≈ 90 FLOP a byte, and at 34 710 it is about 181, further away still. Only the GEMM of n = 4 096 (1 365 FLOP a byte in half) follows the ceiling up.\n\nThis is the decoding step of *The key-value cache in text generation*: about 1 operation per byte, memory bound, so fewer bytes help it and faster arithmetic does not.",
    )
    .hint("Raise the tensor slider and watch which kernel's bound stays where it was.")
    .text(
        r#"
**Half the bytes, everywhere they are counted.** A memory-bound kernel gains from half precision through its bytes, not its arithmetic: on laptopone the bound of a SAXPY of 2²⁴ elements goes from 1.05 ms to 0.52 ms, and the GPU's tensor cores have nothing to do with it. Three other places the bytes count:

- **Caches and shared memory.** A tile in shared memory, as in *GPU memory: global, shared, registers*, holds twice as many elements in half precision; for the same reuse the tile can be larger, or two can fit where one did.
- **Transfers.** *Host and device: transfers and pinned memory* priced laptopone's link at 7.88 GB/s at its ceiling: a batch of activations sent across it in half precision takes half the time.
- **Capacity.** A tensor that did not fit in 4 GB may fit in half, as the training lab's batch of 32 768 did in fp16.

But a kernel that only casts is itself memory bound: reading fp32 and writing fp16 moves 6 bytes an element, paid every time a tensor changes type. The autocast rows above paid it twice a product. Keep tensors in the half type across a chain of operations where the lists allow, and let the cast happen once.

The PyTorch numbers come with a caution about claims. NVIDIA's "Train With Mixed Precision" says that "On a V100 GPU, Tensor Cores can speed up matrix multiply and convolution operations by up to 8x in float16 over their float32 equivalents", and PyTorch's Performance Tuning Guide that mixed precision "offers up to 3x overall speedup on Volta and newer GPU architectures". The training lab, *Average gradients by hand, then let DDP do it*, measured its perceptron's step on laptopone at 540 ms in fp32 and 163 ms in fp16: 3.3 times. Your model on your GPU: measure.
"#,
    )
    .about(
        "gemvbound",
        "A matrix-vector product y = A x with A of 4 096 × 4 096 in fp16, x and y fp16. With laptopone's 192 GB/s, what is the least time it can take, in µs?",
        (gemv_us * 10.0).round() / 10.0,
        2.0,
        "µs",
        &format!(
            "It reads A once, 4 096² × 2 = 33 554 432 bytes, plus x read and y written, 2 × 4 096 × 2 = 16 384: 33 570 816 bytes ÷ 192 × 10⁹ bytes a second = {} µs. Its 2 × 4 096² FLOP would take 33.5 × 10⁶ ÷ 17.36 × 10¹² ≈ 1.9 µs at the tensor ceiling: nearly a hundred times less, so the memory is the bound. In fp32 the same bound is {} µs.\n\nThe tempting slip is to count the arithmetic, or to count A twice as a matrix product would; a GEMV touches each element of A exactly once.",
            tidy(gemv_us, 1),
            tidy(gemv32_us, 1),
        ),
    )
    .hint("Count the bytes: the matrix, plus the two vectors. Then divide by the bandwidth.")
    .text(&format!(
        r#"
**The conditions for the fast path.** NVIDIA's "Train With Mixed Precision" (4.1, *Satisfying Tensor Core Shape Constraints*): "On FP16 inputs, all three dimensions (M, N, K) must be multiples of 8", and for convolutions "input and output channels must be multiples of 8"; it adds "Choose mini-batch to be a multiple of 8", "Choose linear layer dimensions to be a multiple of 8", "pad vocabulary to be a multiple of 8". Those were requirements once. Its companion "Matrix Multiplication Background" (2.2) puts it in bytes and dates it: "Performance is better when equivalent matrix dimensions M, N, and K are aligned to multiples of 16 bytes (or 128 bytes on A100)", so multiples of 8 for FP16, 4 for TF32, 16 for INT8, and "With NVIDIA cuBLAS versions before 11.0 or NVIDIA cuDNN versions before 7.6.3, this is a requirement to use Tensor Cores". cuBLAS 13.2 (2.1.11) agrees: "Aside from FP8, there are no longer any restrictions on matrix dimensions and memory alignments", but best performance wants each leading dimension and each of m, n, k times its type's size to be a multiple of 16 bytes, and the pointers aligned to 16.

So today an odd size still reaches the tensor cores, through a slower kernel. `mm.py align` and the profiler on laptopone:

```
{RUN_ALIGN}
```

```
{RUN_PROF}
```

At n = 4 095 the profiler names `cutlass_75_tensorop_f16_s1688gemm_…_align1`: still `tensorop`, but a kernel for alignment 1, at 12.9 TFLOP/s against 16.0 at 4 096. 4 088, a multiple of 8, and 4 092, a multiple of 4 only (8 bytes in fp16, which the rule calls unaligned), both ran at 14.6, slower than 4 096 but alike: on laptopone the clear penalty came at 4 095, with an `align1` kernel. The rule is the documentation's; this run does not show the line at 16 bytes. A layer of 1 003 outputs pads to 1 008 for the cost of five rows. The names are also how you **check** the path: "Train With Mixed Precision" (its FAQ) says to look in a profile "for kernel names including the strings `[i|s|h]884` or `[i|s|h]1688`", written for Volta and Turing. On laptopone the tensor-core kernels say `tensorop`, `s1688` or `s16816`, the fp32 one `sgemm` without them. The kernel names are not documented as an interface; when in doubt, time it with and without, as `mm.py` does.
"#
    ))
    .figure(
        fig("tc-path"),
        "One matrix product C = A·B as a library sees it: A is M × K, B is K × N. For a PyTorch `nn.Linear`, M is the batch (with every other leading dimension), K the input features, N the output features. Set the type and the three sizes; the GPU is set by the step. The figure checks the documented conditions in order: that the GPU has tensor cores (compute capability 7.0 and up, cuBLAS 2.1.11), that it has them for this type (Ampere Tuning Guide 1.4.1.5: TF32 and BF16 from Ampere, INT8 from Turing; plain FP32 never), and that M, N and K are multiples of 16 bytes (cuBLAS 2.1.11, \"Matrix Multiplication Background\" 2.2). The first two decide whether the tensor cores are used; the third, since cuBLAS 11, only whether the fastest kernels are.",
    )
    .goal(
        "tf32fix",
        "This layer is a `float32` product of a batch of 4 096 by a weight of 1 024 inputs by 4 096 outputs on laptopone, with PyTorch's defaults. Put it on the tensor cores at full alignment with one change, keeping its float32 tensors.",
        fig("tc-path").set("ty", 0).set("m", 4096).set("n", 4096).set("k", 1024),
        "tc=1&aligned=1&changes=1&ty=1",
        "Choose FP32 + TF32: in PyTorch, `torch.backends.cuda.matmul.allow_tf32 = True` or `torch.set_float32_matmul_precision(\"high\")`. The sizes are multiples of 4 already, the 16 bytes TF32 needs. On laptopone the flag took square products of n = 4 096 from about 4.1 to 8.2 TFLOP/s.\n\nFP16 or BF16 also reach the tensor cores, at twice that again, but they change the tensors' type (autocast, or `.half()`), and the error, as the next part shows. INT8 is a different model, quantised, not a flag.",
    )
    .hint("Plain FP32 never uses tensor cores. Which type keeps float32 tensors and still does?")
    .goal(
        "padfix",
        "A float16 classifier layer: a batch of 512, 768 input features, 1 003 classes, on laptopone. It reaches the tensor cores already, but not the fast kernels. Fix it with one change.",
        fig("tc-path").set("ty", 2).set("m", 512).set("n", 1003).set("k", 768),
        "tc=1&aligned=1&changes=1",
        "Pad the classes to a multiple of 8: 1 008. 1 003 × 2 bytes = 2 006, not a multiple of 16; 1 008 × 2 = 2 016 is. The five extra outputs are never used: mask them in the loss, or drop their logits. That is \"pad vocabulary to be a multiple of 8\" of NVIDIA's guide, for the same reason.\n\nOn laptopone the cost of a bad size was about a fifth of the rate (12.9 against 16.0 TFLOP/s at 4 095 and 4 096).",
    )
    .hint("Which of M, N, K fails the rule? Find the next multiple of 8 above it.")
    .text(&format!(
        r#"
**What it does to the answer.** TF32 is a format for the unit's inputs. The Ampere Tuning Guide (1.4.1.5): "TF32 provides 8-bit exponent, 10-bit mantissa and 1 sign-bit", fp32's range with half precision's mantissa; "TF32 is a new 19-bit Tensor Core format". The note "CUDA semantics": TF32 means "rounding input data to have 10 bits of mantissa, and accumulating results with FP32 precision". cuBLAS 2.2.10, for `CUBLAS_TF32_TENSOR_OP_MATH`: "input conversions round to nearest even." Two inputs of 11 significant bits each multiply to at most 22, which fp32's 24 hold exactly: the error is in the rounding of the inputs and in the sums, not in the products.

Run here: `tf32.rs` models that unit on the CPU. It keeps 10 of each input's 23 stored bits, rounding to nearest (ties to even) or cutting the rest off, multiplies and sums in `f32`, and compares with `f64`, for uniform numbers on [0, 1) from a fixed generator. A model of the documented behaviour, not a GPU:

```
{RUN_TF32_RS}
```

On laptopone, `err.py` does the same with PyTorch for real, at n = 1 024, against float64 on the CPU:

```
{RUN_ERR}
```

and at n = 4 096 the first block:

```
{RUN_ERR4096}
```

What the runs show, and no more:

- **TF32 is about 60 times fp32's error** here (6.6 × 10⁻⁵ against 1.1 × 10⁻⁶), close to the model's 5.2 × 10⁻⁵. The note's own example (10 240 × 10 240 on an A100) found relative errors of 0.0022 against 0.000039 and called TF32 "~7x faster on A100"; on laptopone it was about twice.
- **The GPU rounds to nearest.** Against the exact product of inputs rounded to nearest, its TF32 result is off by 1.4 × 10⁻⁵; against inputs cut off, by 7.3 × 10⁻⁴. That fits cuBLAS's "round to nearest even".
- **Rounding the output costs more than rounding the inputs.** fp16 inputs alone give 5.7 × 10⁻⁵ (the same as TF32: both keep 10 bits, and these numbers are in fp16's range); with the result stored in fp16 the error is 5.3 × 10⁻⁴, at most half a step of an 11-bit significand, 2⁻¹¹ ≈ 4.9 × 10⁻⁴, plus the rest. bf16's 6.0 × 10⁻³ is more than its output rounding alone, 2⁻⁸ ≈ 3.9 × 10⁻³; this lesson did not take the remainder apart.

Inside the unit the sums are wider than the inputs. The tuning guide's table: Ampere's FP16 instructions accumulate in "FP16 / FP32 (BFloat16 only supports FP32 as accumulator)". cuBLAS chooses by the compute type, and `CUBLAS_COMPUTE_16F` ran twice as fast on laptopone; PyTorch's fp16 products ran at the rate of `CUBLAS_COMPUTE_32F` (16.6 against 16.4 and 32.6). PyTorch documents one more freedom: `allow_fp16_reduced_precision_reduction` (True on laptopone) lets fp16 products do "some intermediate reduced precision reductions (e.g., in fp16 rather than fp32)", and for bf16 "this switch is set to True by default". Set it False if your results need every bit of the fp32 sums.
"#
    ))
    .figure(
        fig("tc-tf32"),
        "Two numbers between 1 and 2, in steps of 2⁻¹⁴, as fp32 values. Each row is its 23 stored mantissa bits: the first 10 are what TF32 keeps, the rest are dropped by rounding to nearest (ties to even), or cut off if you switch rounding off. Below: the exact product (in f64), the fp32 product of the full inputs, and the product of the TF32 inputs, which is exact in fp32 (11 + 11 significant bits ≤ 24). Every value is real bit arithmetic on `f32` in the figure, the same as `tf32.rs`.",
    )
    .goal(
        "worst",
        "With rounding to nearest, find two inputs whose TF32 product is more than 9 × 10⁻⁴ off, relative to the exact product.",
        fig("tc-tf32"),
        "above=0.0009&cut=0",
        "Make both inputs 1 + 2⁻¹¹ = 1.00048828125 (8 steps of 2⁻¹⁴ above 1). Each lies exactly halfway between 1 and 1 + 2⁻¹⁰, and the tie goes to the even neighbour, 1: each is rounded down by 2⁻¹¹ ÷ (1 + 2⁻¹¹) ≈ 4.88 × 10⁻⁴, and the errors add in the product: 1 − 1 ÷ (1 + 2⁻¹¹)² ≈ 9.76 × 10⁻⁴.\n\nThat is about the worst a product of two rounded inputs can be. In a sum of many products the errors have random signs and mostly cancel, which is why the n = 1 024 product above was off by 6.6 × 10⁻⁵, fifteen times less. Switch rounding off: cutting off can lose up to a whole step, 2⁻¹⁰, per input.",
    )
    .hint("The error of one input is largest when it lies exactly halfway between two TF32 numbers and rounds down. Where is the first halfway point above 1?")
    .about(
        "mantissa",
        "TF32 keeps 10 stored mantissa bits and rounds to nearest. What is the largest relative error of rounding one input, in units of 10⁻⁴?",
        4.88,
        0.05,
        "× 10⁻⁴",
        "2⁻¹¹ ≈ 4.88 × 10⁻⁴. With 10 stored bits the significand has 11, so neighbours between 2ᵉ and 2ᵉ⁺¹ are 2ᵉ⁻¹⁰ apart, and rounding to nearest moves a number by at most half that, 2ᵉ⁻¹¹; relative to a number of at least 2ᵉ that is at most 2⁻¹¹. It is the same as half precision's, which also stores 10 bits; bfloat16's, with 7, is 2⁻⁸ ≈ 3.9 × 10⁻³, and fp32's 2⁻²⁴ ≈ 6.0 × 10⁻⁸.\n\nThe tempting answer is 2⁻¹⁰ ≈ 9.8 × 10⁻⁴, the gap itself: that is the bound for cutting off, not for rounding to nearest.",
    )
    .hint("Neighbours near 1 are 2⁻¹⁰ apart. How far can rounding to the nearest one move a number?")
    .text(&format!(
        r#"
**Where autocast puts each layer.** The training lesson listed autocast's float16 and float32 operations from PyTorch's AMP page; on the hardware side the rule reads simply. The float16 list is the products, matrix multiplies and convolutions, the work tensor cores do. The float32 list is what overflows or sums long: softmax, layer and group norms, the losses. Anything on no list runs "in the type defined by their inputs", and when those differ, PyTorch's ordinary type promotion takes the wider: a residual `x + y` of an fp32 input and an fp16 output is fp32.

**Channels last, for convolutions.** NVIDIA's "Convolutional Layers" guide (4.1): "convolutions implemented for Tensor Cores require NHWC layout and are fastest when input tensors are laid out in NHWC", while "NCHW layouts can still be operated on by Tensor Cores, but include some overhead due to automatic transpose operations". PyTorch's default is NCHW. `torch.channels_last` ("Tensor Attributes", 2.15) is "NHWC order", the channels densest; the tutorial "Channels Last Memory Format in PyTorch" converts with `model = model.to(memory_format=torch.channels_last)` once and `input = input.to(memory_format=torch.channels_last)` for every input, and reports "over 22% performance gains" for ResNet-50 with NVIDIA's AMP on GPUs with tensor cores. On laptopone, `conv.py`, one 3 × 3 convolution of 64 channels on 32 images of 56 × 56:

```
{RUN_CONV}
```

Under autocast channels last took 0.72 ms against 1.01, 29% less, and the profiler above shows why in names: in NCHW cuDNN ran `nchwToNhwcKernel` and `nhwcToNchwKernel` around an `nhwc` kernel, the guide's "automatic transpose operations". Two rows contradict a simple story: in fp32 with TF32 off, channels last was slower (2.08 ms against 1.55), and in NCHW the TF32 setting changed nothing. This lesson did not find out why.

**Integers for inference, and graph compilers.** INT8 ran at 57 TOPS through `cublasGemmEx` above, `CUDA_R_8I` inputs with `CUBLAS_COMPUTE_32I` sums, the quantised models of *Quantisation and what it costs in quality*. In practice you meet it through an inference compiler: NVIDIA's TensorRT (11.5.0) "takes trained models from frameworks such as PyTorch and ONNX and compiles them into engines" and "supports mixed precision (FP32/FP16/BF16/FP8/INT8/FP4/INT4)"; in 11.x, INT8 comes from explicit quantisation, Q/DQ layers in the network. And `torch.compile` "Optimizes given model/function using TorchDynamo and specified backend", by default "inductor": compilers like these fuse the casts and elementwise operations around the products, the bytes this lesson counted. Neither was run for this lesson.
"#
    ))
    .figure(
        fig("tc-plan"),
        "A small block run on a batch of fp32 inputs of 1 024 features, under `torch.autocast(\"cuda\", dtype=torch.float16)`: a linear layer to 4 096, a ReLU, a linear layer back to 1 024, the input added back (a residual), a layer norm, a linear layer to 10 classes and the cross-entropy loss. Each row gives the operation's list on PyTorch 2.15's AMP page (as *Mixed precision and gradient accumulation* quoted it). Press the layers you predict run in float32 under autocast, then Check. The bytes are those of each layer's output for the batch you set, in an fp32 run and under autocast; the loss is one fp32 number. The outputs are a model of what the forward pass makes, not all it keeps for the backward pass.",
    )
    .goal(
        "fp32layers",
        "Mark every layer of the block that runs in float32 under autocast, then press Check.",
        fig("tc-plan"),
        "right=1&checked=1",
        "Three: the residual add, the layer norm and the loss. The layer norm and `cross_entropy` are on the float32 list: a norm sums squares over 1 024 features, and a loss takes exponentials and logarithms, the overflow and long sums of the training lesson. The add is on no list, so its inputs decide: the fp32 input x and the fp16 output of the second linear layer promote to fp32.\n\nThe ReLU is the tempting one to mark: it is on no list either, but its input is the first linear layer's fp16 output, so it runs in fp16. And the last linear layer runs in fp16 although its input, the layer norm's output, is fp32: autocast casts it down, because `linear` is on the float16 list.",
    )
    .hint("Go row by row: a float16-list op runs in fp16, a float32-list op in fp32, and an op on no list in the type of its inputs, the wider one if they differ.")
    .number(
        "actbytes",
        &format!("In the block above, with a batch of {ACT_BATCH}, how many bytes do the outputs of the six layers before the loss take under autocast?"),
        act,
        "bytes",
        &format!(
            "{} bytes. A sample makes 4 096 + 4 096 + 1 024 values in fp16 (the two linear layers and the ReLU: 18 432 bytes), 1 024 + 1 024 in fp32 (the add and the norm: 8 192 bytes), and 10 in fp16 (20 bytes): {} bytes, × {ACT_BATCH} = {} bytes. In fp32 every one of the {} values is 4 bytes: {} bytes a sample, so autocast's outputs are {} of fp32's.\n\nThe tempting answer is half of fp32's, as if every layer ran in fp16; the residual and the norm keep 4 bytes, and in a real network such layers are a large share of the activations.",
            grouped(act as u128),
            grouped(b16 as u128),
            grouped(act as u128),
            grouped(b32 as u128 / 4),
            grouped(b32 as u128),
            pct(b16 as f64 / b32 as f64),
        ),
    )
    .with(fig("tc-plan").set("batch", ACT_BATCH))
    .hint("Bytes a sample: each layer's output features times 2 for fp16 or 4 for fp32. Then times the batch.")
    .task(&format!(
        r#"
Measure your own on laptopone, in a folder of your own, with the toolkit of *Writing and launching a kernel* and the virtual environment of *Where the time goes in a training step*. These are the programs as run for this lesson.

`info.py`:

```python
{INFO_PY}
```

`mm.py`:

```python
{MM_PY}
```

`err.py`:

```python
{ERR_PY}
```

`conv.py`:

```python
{CONV_PY}
```

`prof.py`:

```python
{PROF_PY}
```

`gemm.cu`:

```cpp
{GEMM_CU}
```

And the model of TF32 rounding, `tf32.rs`, which runs on any machine with Rust (`rustc -O --edition 2024 tf32.rs && ./tf32`):

```rust
{TF32_RS}
```

```bash
. ~/cuda/env.sh
source .venv/bin/activate                    # in the folder of the training course's environment
nvidia-smi                                   # nothing else on the GPU?
cat /sys/class/power_supply/A*/online        # 1: on mains power
python3 info.py
for m in fp32 tf32 fp16 bf16 autocast align; do python3 mm.py $m; done
python3 err.py 1024
python3 conv.py
python3 prof.py
nvcc -O2 -arch=sm_86 -o gemm gemm.cu -lcublas -Xlinker -rpath,$CUDA_ENV/lib
./gemm 1024; ./gemm 4096
nvidia-smi --query-gpu=temperature.gpu,clocks.sm,power.draw --format=csv
```

Write down each plateau and compare its ratios with the whitepaper's 4 : 2 : 1. Then predict before you run: `mm.py` with n = 4 104 and 4 100 in the align list; `conv.py` with 3 input channels, as a network's first layer has; `err.py` with `torch.randn` in place of `torch.rand` (entries near zero make the elementwise relative error meaningless: measure it against the largest entry instead). The largest run, n = 8 192 in fp32, needs about 1 GiB of the GPU; on 2 GB halve the largest n. laptoptwo's MX150 has no tensor cores and cannot run CUDA 13 programs; laptopthree and the Mac have no Nvidia GPU, and run `tf32.rs` only.
"#
    ))
    .text(
        r#"
**What you can do now**

- Say what a tensor core is from NVIDIA's documentation, and which precisions Volta, Turing and Ampere give it, including which Ampere chip has FP64.
- Reach it from cuBLAS by the compute type, from PyTorch by autocast or by the TF32 settings, and know PyTorch 2.15's defaults: TF32 off for products, on for convolutions.
- Check that a product took the tensor-core path, by the kernel's name in a profile or by timing it with and without.
- Predict from the roofline whether half precision helps a kernel through its bytes, its arithmetic, or both, and when a faster unit cannot help at all.
- Size layers to the documented multiples of 16 bytes, and pad what does not fit.
- Bound the error of TF32 and of half-precision inputs and outputs, and say which operations autocast keeps in float32.
- Quote laptopone's rates: about 4 TFLOP/s in fp32, 8 in TF32, 16 in fp16 and bf16 with fp32 sums, 32 with fp16 sums, 57 TOPS in int8.

Next: More than one GPU in a machine.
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

/// A share as a percentage, whole: "59%".
fn pct(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 0))
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// A small positive number as "6.6 × 10⁻⁵".
fn sci(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let exp = value.abs().log10().floor() as i32;
    let mant = value / 10f64.powi(exp);
    let sup: String = exp
        .to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            _ => '⁹',
        })
        .collect();
    format!("{} × 10{sup}", tidy(mant, 2))
}

/// A time in seconds, in the unit that reads best.
fn time(seconds: f64) -> String {
    if seconds < 1e-3 {
        format!("{} µs", tidy(seconds * 1e6, 1))
    } else {
        format!("{} ms", tidy(seconds * 1e3, 2))
    }
}

// The roofline with two ceilings.

/// A kernel: name, key, FLOP, elements moved, whether it is a product.
const KERNELS: [(&str, &str, f64, f64, bool); 4] = [
    ("SAXPY", "saxpy", 33_554_432.0, 50_331_648.0, false),
    ("GEMV 4096", "gemv", 33_554_432.0, 16_785_408.0, true),
    ("GEMM 256", "gemm256", 33_554_432.0, 196_608.0, true),
    (
        "GEMM 4096",
        "gemm4096",
        137_438_953_472.0,
        50_331_648.0,
        true,
    ),
];

/// A kernel on laptopone's roofline, in single or half precision.
#[derive(Clone, Debug)]
pub struct Roof {
    kernel: usize,
    half: bool,
    /// The CUDA-core ceiling, GFLOP/s.
    cores: u32,
    /// The tensor-core ceiling, GFLOP/s.
    tensor: u32,
}

impl Roof {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            kernel: stop(spec.number("kernel", 0.0), 0, 3) as usize,
            half: spec.flag("half"),
            cores: stop(spec.number("cores", FP32_PEAK) / 10.0, 50, 4000) * 10,
            tensor: stop(spec.number("tensor", tensor_peak()) / 10.0, 50, 8000) * 10,
        }
    }

    /// The ceiling, the bytes and the bound (seconds) for one precision,
    /// with whether memory binds.
    fn run(&self, half: bool) -> (f64, f64, f64, bool) {
        let (_, _, flop, elems, product) = KERNELS[self.kernel];
        let ceiling = if half && product {
            f64::from(self.tensor)
        } else {
            f64::from(self.cores)
        };
        let bytes = elems * if half { 2.0 } else { 4.0 };
        let (c, m) = (flop / ceiling / 1e9, bytes / LAPTOP_BW / 1e9);
        (ceiling, bytes, c.max(m), m >= c)
    }

    fn gain(&self) -> f64 {
        self.run(false).2 / self.run(true).2
    }

    fn px(intensity: f64) -> f64 {
        let l = intensity.max(0.1).log10().clamp(-1.0, 4.0);
        56.0 + 334.0 * (l + 1.0) / 5.0
    }

    fn py(gflops: f64) -> f64 {
        let l = gflops.max(10.0).log10().clamp(1.0, 5.0);
        180.0 - 160.0 * (l - 1.0) / 4.0
    }
}

impl Figure for Roof {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.rect((56.0, 20.0, 334.0, 160.0), 0.0, "lf-box");
        for (g, name) in [(100.0, "100"), (1000.0, "1 000"), (10_000.0, "10 000")] {
            let y = Self::py(g);
            svg.line((56.0, y), (390.0, y), "lf-rule");
            svg.text((52.0, y + 4.0), "lf-end lf-tiny lf-muted", name);
        }
        for (i, name) in [(1.0, "1"), (10.0, "10"), (100.0, "100"), (1000.0, "1 000")] {
            let x = Self::px(i);
            svg.line((x, 180.0), (x, 184.0), "lf-line");
            svg.text((x, 195.0), "lf-mid lf-tiny lf-muted", name);
        }
        svg.text((390.0, 195.0), "lf-end lf-tiny lf-muted", "FLOP a byte");
        svg.text((60.0, 32.0), "lf-tiny lf-muted", "GFLOP/s");
        let bw = LAPTOP_BW;
        for (ceiling, class, name) in [
            (f64::from(self.cores), "lf-line", "CUDA cores"),
            (f64::from(self.tensor), "lf-accent-line", "tensor cores"),
        ] {
            let ridge = ceiling / bw;
            svg.line(
                (Self::px(0.1), Self::py(bw * 0.1)),
                (Self::px(ridge), Self::py(ceiling)),
                "lf-rule lf-dash",
            );
            svg.line(
                (Self::px(ridge), Self::py(ceiling)),
                (390.0, Self::py(ceiling)),
                class,
            );
            svg.text(
                (386.0, Self::py(ceiling) - 4.0),
                "lf-end lf-tiny",
                &format!("{name} {}", grouped(ceiling as u128)),
            );
        }
        let (name, _, flop, _, _) = KERNELS[self.kernel];
        for half in [false, true] {
            let (ceiling, bytes, _, _) = self.run(half);
            let i = flop / bytes;
            let (x, y) = (Self::px(i), Self::py((bw * i).min(ceiling)));
            let chosen = half == self.half;
            svg.circle(
                (x, y),
                if chosen { 6.0 } else { 4.0 },
                if chosen {
                    "lf-dot lf-chosen"
                } else {
                    "lf-soft"
                },
            );
            svg.text(
                (x + 8.0, y + if half { -6.0 } else { 14.0 }),
                "lf-tiny",
                if half { "half" } else { "fp32" },
            );
        }
        let (c32, b32, t32, m32) = self.run(false);
        let (c16, b16, t16, m16) = self.run(true);
        let lim = |m: bool, c: f64| {
            if m {
                "memory".to_owned()
            } else {
                format!("{} GFLOP/s", grouped(c as u128))
            }
        };
        svg.text((8.0, 220.0), "lf-small lf-bold", name);
        svg.text(
            (8.0, 240.0),
            "lf-small",
            &format!(
                "fp32: {} MB, bound by {}: ≥ {}",
                tidy(b32 / 1e6, 1),
                lim(m32, c32),
                time(t32)
            ),
        );
        svg.text(
            (8.0, 260.0),
            "lf-small",
            &format!(
                "half: {} MB, bound by {}: ≥ {}",
                tidy(b16 / 1e6, 1),
                lim(m16, c16),
                time(t16)
            ),
        );
        svg.text(
            (8.0, 284.0),
            "lf-small lf-bold",
            &format!(
                "half precision: the bounds differ {} times",
                tidy(self.gain(), 2)
            ),
        );
        svg.text(
            (8.0, 304.0),
            "lf-tiny lf-muted",
            "memory 192 GB/s; dashed: the slanted roof up to each ceiling",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "kernel",
                "Kernel",
                &[KERNELS[0].0, KERNELS[1].0, KERNELS[2].0, KERNELS[3].0],
                self.kernel,
            ),
            toggle("half", "Half precision", self.half),
            slider(
                "cores",
                "CUDA-core ceiling",
                (500.0, 40000.0, 10.0),
                f64::from(self.cores),
                format!("{} GFLOP/s", grouped(u128::from(self.cores))),
            ),
            slider(
                "tensor",
                "Tensor-core ceiling",
                (500.0, 80000.0, 10.0),
                f64::from(self.tensor),
                format!("{} GFLOP/s", grouped(u128::from(self.tensor))),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("kernel") {
            self.kernel = k.min(3);
        }
        if action.pressed() == Some("half") {
            self.half = !self.half;
        }
        if let Some(v) = action.set("cores") {
            self.cores = stop(v / 10.0, 50, 4000) * 10;
        }
        if let Some(v) = action.set("tensor") {
            self.tensor = stop(v / 10.0, 50, 8000) * 10;
        }
    }

    fn readout(&self) -> String {
        let (name, ..) = KERNELS[self.kernel];
        let (_, _, t32, m32) = self.run(false);
        let (_, _, t16, m16) = self.run(true);
        let word = |m: bool| if m { "memory" } else { "arithmetic" };
        format!(
            "{name} is bound by {} in fp32, no faster than {}, and by {} in half precision, no faster than {}: the bounds differ {} times.",
            word(m32),
            time(t32),
            word(m16),
            time(t16),
            tidy(self.gain(), 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (_, _, _, mem) = self.run(self.half);
        all_wanted(goal, |key, value| match key {
            "kernel" => value == KERNELS[self.kernel].1,
            "half" => flag(value, self.half),
            "gain" => value
                .parse::<f64>()
                .is_ok_and(|g| (self.gain() - g).abs() < 0.05),
            "bound" => value == if mem { "memory" } else { "compute" },
            "product" => flag(value, KERNELS[self.kernel].4),
            "tensorup" => flag(value, f64::from(self.tensor) > tensor_peak()),
            _ => false,
        })
    }
}

// The path a product takes.

/// A type: its name, its bytes, and the compute capability its tensor cores
/// need (0: none, on any GPU).
const TYPES: [(&str, u32, u32); 5] = [
    ("FP32", 4, 0),
    ("FP32 + TF32", 4, 80),
    ("FP16", 2, 70),
    ("BF16", 2, 80),
    ("INT8", 1, 75),
];

/// One matrix product by its type and shapes, on a GPU of a compute capability.
#[derive(Clone, Debug)]
pub struct Path {
    /// Compute capability times ten: 61, 75 or 86.
    cc: u32,
    ty: usize,
    m: u32,
    n: u32,
    k: u32,
    start: (usize, u32, u32, u32),
}

impl Path {
    pub fn new(spec: &FigureSpec) -> Self {
        let ty = stop(spec.number("ty", 2.0), 0, 4) as usize;
        let m = stop(spec.number("m", 512.0), 1, 8192);
        let n = stop(spec.number("n", 1024.0), 1, 8192);
        let k = stop(spec.number("k", 1024.0), 1, 8192);
        Self {
            cc: stop(spec.number("cc", 86.0), 61, 90),
            ty,
            m,
            n,
            k,
            start: (ty, m, n, k),
        }
    }

    fn has_tc(&self) -> bool {
        self.cc >= 70
    }

    fn type_ok(&self) -> bool {
        let need = TYPES[self.ty].2;
        need > 0 && self.cc >= need
    }

    fn tc(&self) -> bool {
        self.has_tc() && self.type_ok()
    }

    /// The sizes that are not a multiple of 16 bytes.
    fn misaligned(&self) -> Vec<(&'static str, u32)> {
        let b = TYPES[self.ty].1;
        [("M", self.m), ("N", self.n), ("K", self.k)]
            .into_iter()
            .filter(|(_, v)| !(v * b).is_multiple_of(16))
            .collect()
    }

    fn aligned(&self) -> bool {
        self.misaligned().is_empty()
    }

    fn changes(&self) -> u32 {
        let (t, m, n, k) = self.start;
        u32::from(self.ty != t)
            + u32::from(self.m != m)
            + u32::from(self.n != n)
            + u32::from(self.k != k)
    }

    fn gpu(&self) -> &'static str {
        match self.cc {
            61 => "MX150, compute capability 6.1",
            75 => "a Turing GPU, compute capability 7.5",
            _ => "laptopone, compute capability 8.6",
        }
    }

    fn verdict(&self) -> String {
        if !self.has_tc() {
            "CUDA cores: this GPU has no tensor cores".to_owned()
        } else if self.ty == 0 {
            "CUDA cores: plain FP32 never uses tensor cores".to_owned()
        } else if !self.type_ok() {
            format!(
                "CUDA cores or nothing: no {} tensor cores here",
                TYPES[self.ty].0
            )
        } else if self.aligned() {
            "tensor cores, the fastest kernels".to_owned()
        } else {
            "tensor cores, but a slower unaligned kernel".to_owned()
        }
    }
}

impl Figure for Path {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (name, bytes, _) = TYPES[self.ty];
        svg.text((8.0, 18.0), "lf-small lf-muted", self.gpu());
        svg.rect((8.0, 28.0, 384.0, 46.0), 6.0, "lf-c1");
        svg.text(
            (200.0, 48.0),
            "lf-mid lf-small lf-bold",
            &format!(
                "C ({} × {}) = A ({} × {}) · B ({} × {})",
                self.m, self.n, self.m, self.k, self.k, self.n
            ),
        );
        svg.text(
            (200.0, 66.0),
            "lf-mid lf-small",
            &format!("{name}, {bytes} bytes an element"),
        );
        let mis = self.misaligned();
        let rows: [(String, Option<bool>); 3] = [
            (
                "1. the GPU has tensor cores (7.0 and up)".to_owned(),
                Some(self.has_tc()),
            ),
            (
                format!("2. it has them for {name}"),
                if self.has_tc() {
                    Some(self.type_ok())
                } else {
                    None
                },
            ),
            (
                if mis.is_empty() {
                    "3. M, N, K × bytes are multiples of 16".to_owned()
                } else {
                    format!(
                        "3. multiples of 16 bytes: {} fails",
                        mis.iter()
                            .map(|(d, v)| format!("{d} = {v}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                },
                if self.tc() {
                    Some(mis.is_empty())
                } else {
                    None
                },
            ),
        ];
        for (i, (text, ok)) in rows.iter().enumerate() {
            let y = 104.0 + 28.0 * i as f64;
            let (mark, class) = match ok {
                Some(true) => ("holds", "lf-good"),
                Some(false) => ("fails", "lf-bad"),
                None => ("not reached", "lf-muted"),
            };
            svg.text((8.0, y), "lf-small", text);
            svg.text(
                (392.0, y),
                &format!("lf-end lf-small lf-bold {class}"),
                mark,
            );
        }
        let class = if self.tc() && self.aligned() {
            "lf-fill-good"
        } else if self.tc() {
            "lf-fill-warn"
        } else {
            "lf-fill-bad"
        };
        svg.rect((8.0, 190.0, 384.0, 34.0), 6.0, class);
        svg.text((200.0, 212.0), "lf-mid lf-small lf-bold", &self.verdict());
        svg.text(
            (8.0, 250.0),
            "lf-tiny lf-muted",
            &format!(
                "changed from the start: {}",
                crate::kit::counted(self.changes() as usize, "setting", "settings")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "ty",
                "Type",
                &[TYPES[0].0, TYPES[1].0, TYPES[2].0, TYPES[3].0, TYPES[4].0],
                self.ty,
            ),
            slider(
                "m",
                "M (batch)",
                (1.0, 8192.0, 1.0),
                f64::from(self.m),
                self.m.to_string(),
            ),
            slider(
                "n",
                "N (outputs)",
                (1.0, 8192.0, 1.0),
                f64::from(self.n),
                self.n.to_string(),
            ),
            slider(
                "k",
                "K (inputs)",
                (1.0, 8192.0, 1.0),
                f64::from(self.k),
                self.k.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(t) = action.picked("ty") {
            self.ty = t.min(4);
        }
        if let Some(v) = action.set("m") {
            self.m = stop(v, 1, 8192);
        }
        if let Some(v) = action.set("n") {
            self.n = stop(v, 1, 8192);
        }
        if let Some(v) = action.set("k") {
            self.k = stop(v, 1, 8192);
        }
    }

    fn readout(&self) -> String {
        format!(
            "A {} product of {} × {} by {} × {} on {}: {}.",
            TYPES[self.ty].0,
            self.m,
            self.k,
            self.k,
            self.n,
            self.gpu(),
            self.verdict()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "tc" => flag(value, self.tc()),
            "aligned" => flag(value, self.aligned()),
            "changes" => value.parse::<u32>().is_ok_and(|c| c == self.changes()),
            "ty" => value.parse::<usize>().is_ok_and(|t| t == self.ty),
            _ => false,
        })
    }
}

// TF32's rounding.

/// `x` with only the top 10 of its 23 stored mantissa bits, as `tf32.rs`.
fn tf32(x: f32, nearest: bool) -> f32 {
    let mut bits = x.to_bits();
    if nearest {
        bits += 0x0FFF + ((bits >> 13) & 1);
    }
    f32::from_bits(bits & !0x1FFF)
}

/// Steps of 2⁻¹⁴ above 1.
const STEPS: f64 = 16384.0;

/// Two numbers multiplied with and without TF32's rounding.
#[derive(Clone, Debug)]
pub struct Tf32 {
    a: u32,
    b: u32,
    cut: bool,
}

impl Tf32 {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            a: stop(spec.number("a", 4915.0), 0, 16383),
            b: stop(spec.number("b", 11469.0), 0, 16383),
            cut: spec.flag("cut"),
        }
    }

    fn value(i: u32) -> f32 {
        (1.0 + f64::from(i) / STEPS) as f32
    }

    /// The exact product, the fp32 product and the TF32 product.
    fn products(&self) -> (f64, f32, f32) {
        let (a, b) = (Self::value(self.a), Self::value(self.b));
        (
            f64::from(a) * f64::from(b),
            a * b,
            tf32(a, !self.cut) * tf32(b, !self.cut),
        )
    }

    fn errors(&self) -> (f64, f64) {
        let (exact, f, t) = self.products();
        (
            ((f64::from(f) - exact) / exact).abs(),
            ((f64::from(t) - exact) / exact).abs(),
        )
    }
}

impl Figure for Tf32 {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-tiny lf-muted",
            "23 stored mantissa bits: TF32 keeps the first 10",
        );
        for (row, i) in [self.a, self.b].into_iter().enumerate() {
            let x = Self::value(i);
            let bits = x.to_bits() & 0x7F_FFFF;
            let y = 30.0 + 62.0 * row as f64;
            svg.text(
                (8.0, y + 13.0),
                "lf-small lf-bold",
                if row == 0 { "a" } else { "b" },
            );
            for j in 0..23u32 {
                let bit = (bits >> (22 - j)) & 1;
                let cx = 24.0 + 16.0 * f64::from(j);
                let class = if j < 10 { "lf-c1" } else { "lf-soft" };
                svg.rect((cx, y, 15.0, 18.0), 2.0, class);
                svg.text(
                    (cx + 7.5, y + 13.0),
                    "lf-mid lf-small lf-mono",
                    &bit.to_string(),
                );
            }
            let r = tf32(x, !self.cut);
            svg.text(
                (24.0, y + 36.0),
                "lf-small",
                &format!(
                    "{} {} {}",
                    tidy(f64::from(x), 7),
                    if self.cut { "cut to" } else { "rounds to" },
                    tidy(f64::from(r), 7)
                ),
            );
        }
        let (exact, f, t) = self.products();
        let (ef, et) = self.errors();
        svg.text(
            (8.0, 176.0),
            "lf-small",
            &format!("exact a·b      {}", tidy(exact, 9)),
        );
        svg.text(
            (8.0, 198.0),
            "lf-small",
            &format!(
                "fp32 a·b       {}   off by {}",
                tidy(f64::from(f), 9),
                sci(ef)
            ),
        );
        svg.text(
            (8.0, 220.0),
            "lf-small lf-bold",
            &format!(
                "TF32 a·b       {}   off by {}",
                tidy(f64::from(t), 9),
                sci(et)
            ),
        );
        svg.text(
            (8.0, 250.0),
            "lf-tiny lf-muted",
            &format!(
                "{}: one input can move by at most {}",
                if self.cut {
                    "cutting off"
                } else {
                    "rounding to nearest"
                },
                if self.cut { "2⁻¹⁰" } else { "2⁻¹¹" }
            ),
        );
        svg.text(
            (8.0, 270.0),
            "lf-tiny lf-muted",
            "relative errors against the exact product",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "a",
                "a",
                (0.0, 16383.0, 1.0),
                f64::from(self.a),
                tidy(f64::from(Self::value(self.a)), 7),
            ),
            slider(
                "b",
                "b",
                (0.0, 16383.0, 1.0),
                f64::from(self.b),
                tidy(f64::from(Self::value(self.b)), 7),
            ),
            toggle("cut", "Cut off instead of rounding", self.cut),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("a") {
            self.a = stop(v, 0, 16383);
        }
        if let Some(v) = action.set("b") {
            self.b = stop(v, 0, 16383);
        }
        if action.pressed() == Some("cut") {
            self.cut = !self.cut;
        }
    }

    fn readout(&self) -> String {
        let (ef, et) = self.errors();
        format!(
            "{} times {}: the fp32 product is off by {} and the product of the inputs {} to TF32 by {}.",
            tidy(f64::from(Self::value(self.a)), 7),
            tidy(f64::from(Self::value(self.b)), 7),
            sci(ef),
            if self.cut { "cut" } else { "rounded" },
            sci(et),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "above" => value.parse::<f64>().is_ok_and(|v| self.errors().1 > v),
            "cut" => flag(value, self.cut),
            _ => false,
        })
    }
}

// autocast's plan for a block.

#[derive(Clone, Copy, Debug, PartialEq)]
enum List {
    Half,
    Float,
    None,
}

/// A layer: name, output features a sample (0: the loss, one number), list,
/// bytes of its output element under autocast.
const LAYERS: [(&str, u32, List, u32); 7] = [
    ("linear 1024 → 4096", 4096, List::Half, 2),
    ("relu", 4096, List::None, 2),
    ("linear 4096 → 1024", 1024, List::Half, 2),
    ("add the input x", 1024, List::None, 4),
    ("layer_norm", 1024, List::Float, 4),
    ("linear 1024 → 10", 10, List::Half, 2),
    ("cross_entropy", 0, List::Float, 4),
];

/// The block under autocast, with the layers you predict run in float32.
#[derive(Clone, Debug)]
pub struct Plan {
    batch: u32,
    marked: [bool; 7],
    checked: bool,
}

impl Plan {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            batch: stop(spec.number("batch", 32.0), 1, 256),
            marked: [false; 7],
            checked: false,
        }
    }

    /// Bytes a sample of the six layers' outputs before the loss: fp32, autocast.
    fn sample_bytes() -> (u64, u64) {
        LAYERS[..6].iter().fold((0, 0), |(a, b), (_, f, _, s)| {
            (a + u64::from(*f) * 4, b + u64::from(*f) * u64::from(*s))
        })
    }

    fn right(&self) -> bool {
        LAYERS.iter().zip(self.marked).all(|(l, m)| m == (l.3 == 4))
    }

    fn wrong(&self) -> usize {
        LAYERS
            .iter()
            .zip(self.marked)
            .filter(|(l, m)| *m != (l.3 == 4))
            .count()
    }
}

impl Figure for Plan {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 16.0), "lf-tiny lf-muted", "layer");
        svg.text((170.0, 16.0), "lf-tiny lf-muted", "AMP list");
        svg.text((262.0, 16.0), "lf-tiny lf-muted", "you say");
        svg.text((392.0, 16.0), "lf-end lf-tiny lf-muted", "runs in");
        for (i, (name, _, list, s)) in LAYERS.iter().enumerate() {
            let y = 26.0 + 30.0 * i as f64;
            let marked = self.marked[i];
            let label = format!(
                "{name}: {}",
                if marked {
                    "marked float32"
                } else {
                    "not marked"
                }
            );
            svg.hit(&format!("layer:{i}"), &label, |s| {
                s.rect(
                    (4.0, y, 392.0, 26.0),
                    4.0,
                    if marked { "lf-bit lf-chosen" } else { "lf-bit" },
                );
            });
            svg.text((10.0, y + 17.0), "lf-small", name);
            svg.text(
                (170.0, y + 17.0),
                "lf-small lf-muted",
                match list {
                    List::Half => "float16",
                    List::Float => "float32",
                    List::None => "none",
                },
            );
            svg.text(
                (262.0, y + 17.0),
                "lf-small lf-bold",
                if marked { "float32" } else { "float16" },
            );
            if self.checked {
                let truth = if *s == 4 { "float32" } else { "float16" };
                let ok = marked == (*s == 4);
                svg.text(
                    (390.0, y + 17.0),
                    &format!("lf-end lf-small {}", if ok { "lf-good" } else { "lf-bad" }),
                    &format!("{truth} {}", if ok { "✓" } else { "✗" }),
                );
            } else {
                svg.text((390.0, y + 17.0), "lf-end lf-small lf-muted", "?");
            }
        }
        let (b32, b16) = Self::sample_bytes();
        let n = u64::from(self.batch);
        svg.text(
            (8.0, 248.0),
            "lf-small",
            &format!("outputs for a batch of {}:", self.batch),
        );
        if self.checked {
            svg.text(
                (8.0, 268.0),
                "lf-small lf-bold",
                &format!(
                    "fp32 {} bytes, autocast {} bytes ({})",
                    grouped(u128::from(b32 * n + 4)),
                    grouped(u128::from(b16 * n + 4)),
                    pct((b16 * n + 4) as f64 / (b32 * n + 4) as f64)
                ),
            );
        } else {
            svg.text(
                (8.0, 268.0),
                "lf-small lf-bold",
                &format!(
                    "fp32 {} bytes; autocast after Check",
                    grouped(u128::from(b32 * n + 4))
                ),
            );
        }
        svg.text(
            (8.0, 290.0),
            "lf-tiny lf-muted",
            "press a layer to mark it float32; the loss is one number",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "batch",
                "Batch",
                (1.0, 256.0, 1.0),
                f64::from(self.batch),
                self.batch.to_string(),
            ),
            button("check", "Check", true),
            button(
                "clear",
                "Clear",
                self.marked.iter().any(|m| *m) || self.checked,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("batch") {
            self.batch = stop(v, 1, 256);
        }
        if let Some(i) = action.hit("layer:").and_then(|i| i.parse::<usize>().ok())
            && i < LAYERS.len()
        {
            self.marked[i] = !self.marked[i];
            self.checked = false;
        }
        match action.pressed() {
            Some("check") => self.checked = true,
            Some("clear") => {
                self.marked = [false; 7];
                self.checked = false;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let marked: Vec<&str> = LAYERS
            .iter()
            .zip(self.marked)
            .filter(|(_, m)| *m)
            .map(|((name, ..), _)| *name)
            .collect();
        let said = if marked.is_empty() {
            "No layer is marked float32".to_owned()
        } else {
            format!("Marked float32: {}", marked.join(", "))
        };
        if self.checked {
            format!(
                "{said}; checked, {} wrong; a batch of {} makes {} bytes of outputs in fp32 and {} under autocast.",
                self.wrong(),
                self.batch,
                grouped(u128::from(
                    Self::sample_bytes().0 * u64::from(self.batch) + 4
                )),
                grouped(u128::from(
                    Self::sample_bytes().1 * u64::from(self.batch) + 4
                )),
            )
        } else {
            format!("{said}; not checked yet.")
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "right" => flag(value, self.right()),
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

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    #[test]
    fn the_lesson_holds_together() {
        let lesson = tensor();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 6);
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
                assert!(spec.id.starts_with("tc-"), "{}", spec.id);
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
        assert!((number(".gemvbound") - 174.8).abs() < 1e-9);
        assert!((number(".mantissa") - 2f64.powi(-11) * 1e4).abs() < 0.01);
        assert_eq!(number(".actbytes"), 1_705_216.0);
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
        assert!(!all.contains("{RUN") && !all.contains("{GEMM") && !all.contains("@@"));
        assert!(all.contains("Next: More than one GPU in a machine."));
        assert!(!all.contains("thinkpad") && !all.contains("acer") && !all.contains("bobby"));
        assert!(!all.contains("100.69") && !all.contains("learn-compute"));
        for part in [
            MM_PY,
            ERR_PY,
            CONV_PY,
            PROF_PY,
            INFO_PY,
            GEMM_CU,
            TF32_RS,
            RUN_FP32,
            RUN_TF32,
            RUN_FP16,
            RUN_BF16,
            RUN_AUTO,
            RUN_ALIGN,
            RUN_GEMM,
            RUN_ERR,
            RUN_ERR4096,
            RUN_CONV,
            RUN_PROF,
            RUN_INFO,
            RUN_TF32_RS,
        ] {
            assert!(all.contains(part), "{}", &part[..40]);
        }
        assert!(
            matches!(steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
    }

    #[test]
    fn the_runs_say_what_the_text_says() {
        assert!(GEMM_CU.contains(GEMM_CALL));
        assert!(
            RUN_INFO.contains("matmul.allow_tf32 False")
                && RUN_INFO.contains("cudnn.allow_tf32 True")
        );
        let rate = |run: &str, n: &str| -> f64 {
            let line = run
                .lines()
                .find(|l| l.contains(&format!("n = {n:>5}")))
                .unwrap();
            line.split_whitespace().nth(3).unwrap().parse().unwrap()
        };
        // Small sizes: every precision about 0.4 TFLOP/s.
        for run in [RUN_FP32, RUN_TF32, RUN_FP16, RUN_BF16] {
            assert!((0.35..0.45).contains(&rate(run, "128")));
        }
        // The plateaus: fp16 about four times fp32, TF32 about twice.
        assert!(rate(RUN_FP16, "4096") / rate(RUN_FP32, "4096") > 3.9);
        let tf = rate(RUN_TF32, "4096") / rate(RUN_FP32, "4096");
        assert!((1.9..2.1).contains(&tf));
        assert!(rate(RUN_TF32, "2048") >= 8.1 && rate(RUN_TF32, "4096") <= 8.3);
        // Alignment: 4095 slower than 4096 by about a fifth.
        assert!((rate(RUN_ALIGN, "4095") / rate(RUN_ALIGN, "4096") - 0.805).abs() < 0.01);
        // cuBLAS ratios at 4096: 32.6 : 16.4 : 8.0, about 4 : 2 : 1.
        let gemm = |name: &str| -> f64 {
            let line = RUN_GEMM.lines().skip(9).find(|l| l.contains(name)).unwrap();
            line.split_whitespace()
                .rev()
                .nth(1)
                .unwrap()
                .parse()
                .unwrap()
        };
        let (h16, h32, t32) = (
            gemm("COMPUTE_16F "),
            gemm("fp16 in, fp16 out, COMPUTE_32F "),
            gemm("FAST_TF32"),
        );
        assert!((h16 / h32 - 2.0).abs() < 0.05 && (h32 / t32 - 2.0).abs() < 0.1);
        assert!(RUN_GEMM.contains("5.39 T/s") && RUN_GEMM.contains("56.70 T/s"));
        // The model's peaks, and the measured share of each.
        assert!((tensor16() - 34_713.6).abs() < 0.01);
        assert_eq!(tensor_peak(), 17_360.0);
        assert!((h32 * 1000.0 / tensor_peak() - 0.947).abs() < 0.005);
        assert!((h16 * 1000.0 / tensor16() - 0.94).abs() < 0.005);
        // Errors.
        assert!(RUN_ERR.contains("6.64e-05") && RUN_ERR.contains("1.10e-06"));
        assert!(RUN_ERR.contains("rounded: 1.43e-05") && RUN_ERR.contains("cut off: 7.31e-04"));
        assert!(RUN_TF32_RS.contains("tf32 rounded 5.16e-5"));
        // Convolution: channels last 29% less under autocast.
        assert!((1.0f64 - 0.718 / 1.009 - 0.29).abs() < 0.005);
        assert!(RUN_PROF.contains("align1") && RUN_PROF.contains("nchwToNhwcKernel"));
        assert!(RUN_PROF.contains("ampere_sgemm_128x64_nn"));
    }

    #[test]
    fn tf32_rounds_as_the_documentation_says() {
        // 1 + 2^-11 is a tie: to even, down to 1. 1 + 3 * 2^-11 is a tie up.
        let tie = 1.0 + 2f32.powi(-11);
        assert_eq!(tf32(tie, true), 1.0);
        assert_eq!(
            tf32(1.0 + 3.0 * 2f32.powi(-11), true),
            1.0 + 2.0 * 2f32.powi(-10)
        );
        assert_eq!(tf32(1.0 + 2f32.powi(-12), true), 1.0);
        assert_eq!(
            tf32(1.0 + 0.75 * 2f32.powi(-10), true),
            1.0 + 2f32.powi(-10)
        );
        assert_eq!(tf32(1.0 + 0.75 * 2f32.powi(-10), false), 1.0);
        // The rounding error of one input never passes 2^-11, cut never 2^-10.
        for i in 0..16384u32 {
            let x = Tf32::value(i);
            let r = f64::from(tf32(x, true));
            let c = f64::from(tf32(x, false));
            let x = f64::from(x);
            assert!(((r - x) / x).abs() <= 2f64.powi(-11));
            assert!(((c - x) / x).abs() < 2f64.powi(-10));
        }
        // The product of two TF32 numbers is exact in f32.
        let (a, b) = (tf32(1.3, true), tf32(1.7, true));
        assert_eq!(f64::from(a * b), f64::from(a) * f64::from(b));
        assert!(TF32_RS.contains("bits += 0x0FFF + ((bits >> 13) & 1);"));
    }

    #[test]
    fn the_roof_bounds_and_its_goals() {
        let mut r = Roof::new(&fig("tc-roof"));
        assert!(!r.reached("half=1&gain=2&bound=memory"));
        // SAXPY: 1.05 ms, half 0.52.
        assert!((r.run(false).2 - 0.001_048_576).abs() < 1e-9);
        r.act(&press("half"));
        assert!((r.gain() - 2.0).abs() < 1e-9);
        assert!(r.reached("half=1&gain=2&bound=memory"));
        // GEMM 4096 gains 2 from the ceiling, compute bound.
        r.act(&choose("kernel", 3));
        assert!((r.gain() - 2.0).abs() < 0.01);
        assert!(!r.reached("half=1&gain=2&bound=memory"));
        r.act(&set("tensor", 34_710.0));
        assert!((r.gain() - 4.0).abs() < 0.01);
        assert!(!r.reached("half=1&product=1&tensorup=1&bound=memory"));
        // The GEMV and the small GEMM do not move.
        for k in [1, 2] {
            let mut g = Roof::new(&fig("tc-roof"));
            g.act(&choose("kernel", k));
            g.act(&press("half"));
            let before = g.run(true).2;
            g.act(&set("tensor", 34_710.0));
            assert_eq!(g.run(true).2, before);
            assert!(g.reached("half=1&product=1&tensorup=1&bound=memory"));
            assert!(g.reached("half=1&gain=2&bound=memory"));
        }
        let mut s = Roof::new(&fig("tc-roof"));
        s.act(&choose("kernel", 0));
        s.act(&press("half"));
        s.act(&set("tensor", 34_710.0));
        assert!(!s.reached("half=1&product=1&tensorup=1&bound=memory"));
        let out = r.draw();
        assert!(out.contains("tensor cores 34") && out.contains("GEMM 4096"));
        assert!(r.readout().contains("arithmetic"));
    }

    #[test]
    fn the_path_follows_the_rules() {
        let spec = fig("tc-path")
            .set("ty", 0)
            .set("m", 4096)
            .set("n", 4096)
            .set("k", 1024);
        let mut p = Path::new(&spec);
        assert!(!p.tc() && !p.reached("tc=1&aligned=1&changes=1&ty=1"));
        assert!(p.draw().contains("plain FP32 never"));
        p.act(&choose("ty", 1));
        assert!(p.reached("tc=1&aligned=1&changes=1&ty=1"));
        p.act(&choose("ty", 2));
        assert!(
            !p.reached("tc=1&aligned=1&changes=1&ty=1") && p.reached("tc=1&aligned=1&changes=1")
        );
        // The classifier: N = 1003 fails, 1008 holds.
        let spec = fig("tc-path")
            .set("ty", 2)
            .set("m", 512)
            .set("n", 1003)
            .set("k", 768);
        let mut c = Path::new(&spec);
        assert!(c.tc() && !c.aligned() && !c.reached("tc=1&aligned=1&changes=1"));
        assert!(c.draw().contains("N = 1003 fails"));
        c.act(&set("n", 1008.0));
        assert!(c.reached("tc=1&aligned=1&changes=1"));
        // TF32 needs multiples of 4, INT8 of 16.
        c.act(&choose("ty", 1));
        c.act(&set("n", 1004.0));
        assert!(c.aligned());
        c.act(&choose("ty", 4));
        assert!(!c.aligned());
        // BF16 on Turing; FP16 on the MX150.
        let t = Path::new(&fig("tc-path").set("cc", 75).set("ty", 3));
        assert!(t.has_tc() && !t.tc());
        assert!(Path::new(&fig("tc-path").set("cc", 75).set("ty", 2)).tc());
        assert!(!Path::new(&fig("tc-path").set("cc", 61).set("ty", 2)).tc());
        assert!(Path::new(&fig("tc-path").set("cc", 75).set("ty", 4)).tc());
    }

    #[test]
    fn the_tf32_figure_reaches_its_bound() {
        let mut f = Tf32::new(&fig("tc-tf32"));
        assert!(!f.reached("above=0.0009&cut=0"));
        assert!(f.errors().1 < 9e-4 && f.errors().0 < 1e-7);
        f.act(&set("a", 8.0));
        f.act(&set("b", 8.0));
        let e = f.errors().1;
        assert!((e - (1.0 - 1.0 / (1.0 + 2f64.powi(-11)).powi(2))).abs() < 1e-12);
        assert!(f.reached("above=0.0009&cut=0"));
        f.act(&press("cut"));
        assert!(!f.reached("above=0.0009&cut=0"));
        assert!(f.draw().contains("cut to"));
        assert!(f.readout().contains("cut"));
        // The worst a pair can do with rounding to nearest is just under 9.77e-4.
        let mut worst = 0.0f64;
        for a in (0..16384).step_by(8) {
            let g = Tf32 {
                a,
                b: 8,
                cut: false,
            };
            worst = worst.max(g.errors().1);
        }
        assert!(worst < 9.77e-4 && worst > 9.75e-4);
    }

    #[test]
    fn the_plan_counts_bytes_and_checks() {
        let (b32, b16) = Plan::sample_bytes();
        assert_eq!(b32, 45_096);
        assert_eq!(b16, 26_644);
        let mut p = Plan::new(&fig("tc-plan"));
        assert!(!p.reached("right=1&checked=1"));
        for i in [3, 4, 6] {
            p.act(&Action::Hit(format!("layer:{i}")));
        }
        assert!(p.right() && !p.reached("right=1&checked=1"));
        p.act(&press("check"));
        assert!(p.reached("right=1&checked=1"));
        assert!(p.draw().contains("✓") && !p.draw().contains("✗"));
        p.act(&Action::Hit("layer:1".to_owned()));
        assert!(!p.reached("right=1&checked=1"));
        p.act(&press("check"));
        assert!(p.readout().contains("1 wrong"));
        p.act(&press("clear"));
        assert!(!p.right());
        let q = Plan::new(&fig("tc-plan").set("batch", ACT_BATCH));
        assert!(q.draw().contains(&grouped(u128::from(b32 * 64 + 4))));
    }

    #[test]
    fn small_helpers() {
        assert_eq!(sci(6.64e-5), "6.64 × 10⁻⁵");
        assert_eq!(time(0.001_048_576), "1.05 ms");
        assert_eq!(time(174.9e-6), "174.9 µs");
        assert_eq!(pct(0.59), "59%");
    }
}
