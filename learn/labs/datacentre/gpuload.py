"""Load an Nvidia GPU for a few seconds, through the driver alone.

Standard library only: ctypes and the CUDA driver library that the Nvidia
driver installs (libcuda.so.1). No CUDA toolkit, PyTorch or other tool. It
hands the driver a small kernel written in PTX, the GPU's portable
assembly, which the driver compiles for the card: every thread runs a
chain of single-precision multiply-adds. The kernel is launched again and
again until the time is up, then everything is freed.

    python3 -I gpuload.py SECONDS [FMAS]

SECONDS is at most 60. FMAS, the multiply-adds per thread and launch,
defaults to 20000; a launch should take milliseconds, not seconds.
"""
import ctypes
import sys
import time

PTX = rb"""
.version 6.0
.target sm_50
.address_size 64

.visible .entry burn(.param .u64 out, .param .u32 n)
{
    .reg .pred %p;
    .reg .f32 %f<4>;
    .reg .b32 %r<6>;
    .reg .b64 %rd<4>;

    mov.u32 %r1, %tid.x;
    mov.u32 %r2, %ctaid.x;
    mov.u32 %r3, %ntid.x;
    mad.lo.s32 %r1, %r2, %r3, %r1;
    cvt.rn.f32.u32 %f1, %r1;
    mov.f32 %f2, 0f3F7FFFFE;
    mov.f32 %f3, 0f3F000000;
    ld.param.u32 %r4, [n];
LOOP:
    fma.rn.f32 %f1, %f1, %f2, %f3;
    sub.s32 %r4, %r4, 1;
    setp.ne.s32 %p, %r4, 0;
    @%p bra LOOP;
    ld.param.u64 %rd1, [out];
    cvta.to.global.u64 %rd1, %rd1;
    mul.wide.u32 %rd2, %r1, 4;
    add.s64 %rd3, %rd1, %rd2;
    st.global.f32 [%rd3], %f1;
    ret;
}
"""

BLOCKS, THREADS = 1024, 256


def check(err, what):
    if err != 0:
        sys.exit(f"{what} failed: CUDA error {err}")


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    seconds = min(float(sys.argv[1]), 60.0)
    fmas = int(sys.argv[2]) if len(sys.argv) > 2 else 20000
    if seconds <= 0 or fmas < 1:
        sys.exit("SECONDS must be above 0 and FMAS at least 1")
    cuda = ctypes.CDLL("libcuda.so.1")
    dev, ctx, mod, fn = ctypes.c_int(), ctypes.c_void_p(), ctypes.c_void_p(), ctypes.c_void_p()
    out = ctypes.c_uint64()
    check(cuda.cuInit(0), "cuInit")
    check(cuda.cuDeviceGet(ctypes.byref(dev), 0), "cuDeviceGet")
    name = ctypes.create_string_buffer(100)
    check(cuda.cuDeviceGetName(name, 100, dev), "cuDeviceGetName")
    check(cuda.cuDevicePrimaryCtxRetain(ctypes.byref(ctx), dev), "cuDevicePrimaryCtxRetain")
    try:
        check(cuda.cuCtxSetCurrent(ctx), "cuCtxSetCurrent")
        check(cuda.cuModuleLoadData(ctypes.byref(mod), ctypes.c_char_p(PTX)), "cuModuleLoadData")
        check(cuda.cuModuleGetFunction(ctypes.byref(fn), mod, b"burn"), "cuModuleGetFunction")
        check(cuda.cuMemAlloc_v2(ctypes.byref(out), ctypes.c_size_t(BLOCKS * THREADS * 4)),
              "cuMemAlloc")
        arg_out, arg_n = ctypes.c_uint64(out.value), ctypes.c_uint32(fmas)
        args = (ctypes.c_void_p * 2)(ctypes.addressof(arg_out), ctypes.addressof(arg_n))
        print(f"{name.value.decode()}: {BLOCKS} blocks of {THREADS} threads, "
              f"{fmas} multiply-adds each, for {seconds:g} s", flush=True)
        start = time.monotonic()
        launches, longest = 0, 0.0
        while time.monotonic() - start < seconds:
            t = time.monotonic()
            check(cuda.cuLaunchKernel(fn, BLOCKS, 1, 1, THREADS, 1, 1, 0, None, args, None),
                  "cuLaunchKernel")
            check(cuda.cuCtxSynchronize(), "cuCtxSynchronize")
            longest = max(longest, time.monotonic() - t)
            launches += 1
        took = time.monotonic() - start
        flops = 2.0 * BLOCKS * THREADS * fmas * launches / took
        print(f"{launches} launches in {took:.1f} s, longest {longest * 1000:.1f} ms, "
              f"about {flops / 1e9:.0f} GFLOP/s")
        check(cuda.cuMemFree_v2(out), "cuMemFree")
        check(cuda.cuModuleUnload(mod), "cuModuleUnload")
    finally:
        cuda.cuDevicePrimaryCtxRelease_v2(dev)


if __name__ == "__main__":
    main()
