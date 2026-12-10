"""The library's convolution on the same data: PyTorch's conv2d, which calls
cuDNN, against data/conv2d, checked as conv2d.cu checks, and timed with CUDA
events the same way (one warm-up, then the median of 9).

    python cuda/conv_torch.py [data]

PyTorch's conv2d is a cross-correlation, the filter not flipped, as in the
kernels here; padding=r gives the zero border. It runs twice: with
torch.backends.cudnn.allow_tf32 False, which keeps float32 and must pass the
check, and True, PyTorch's default, where cuDNN may round the inputs to TF32
(*Mixed precision and tensor cores*) and the check may fail.
"""

import sys

import numpy as np
import torch
import torch.nn.functional as F

RUNS = 9
U = 2.0**-24


def read_array(path):
    raw = open(path, "rb").read()
    if len(raw) < 16 or raw[:4] != b"CKF1":
        sys.exit(f"{path} is not a .f32 file of this build")
    rows, cols, reserved = np.frombuffer(raw[4:16], dtype="<u4")
    if reserved != 0 or len(raw) != 16 + 4 * int(rows) * int(cols):
        sys.exit(f"{path} is not a .f32 file of this build")
    return np.frombuffer(raw[16:], dtype="<f4").reshape(int(rows), int(cols))


def read_params(folder):
    with open(f"{folder}/params.txt") as f:
        return dict(line.split(maxsplit=1) for line in f.read().splitlines() if line)


def check(what, got, want, scale, tol):
    err = np.abs(got.astype(np.float64) - want.astype(np.float64))
    with np.errstate(divide="ignore", invalid="ignore"):
        units = np.where(err == 0, 0.0, err / (U * scale.astype(np.float64)))
    units = np.nan_to_num(units, nan=np.inf)
    bad = int((units > tol).sum())
    if bad:
        print(f"check {what:<8} FAILED: {bad} of {units.size} elements past {tol:.0f} units; worst {units.max():.1f}")
    else:
        print(f"check {what:<8} passed: worst {units.max():.2f} units of {tol:.0f}")
    return bad == 0


def main():
    folder = (sys.argv[1] if len(sys.argv) > 1 else "data") + "/conv2d"
    p = read_params(folder)
    if p["border"].strip() != "zero":
        sys.exit("the zero border only")
    r, tol = int(p["radius"]), float(p["tol"])
    image, filt = read_array(f"{folder}/input.f32"), read_array(f"{folder}/filter.f32")
    want, scale = read_array(f"{folder}/want.f32"), read_array(f"{folder}/scale.f32")
    dev = torch.device("cuda")
    print(f"PyTorch {torch.__version__}, cuDNN {torch.backends.cudnn.version()}, {torch.cuda.get_device_name(dev)}")
    x = torch.from_numpy(image.copy()).to(dev)[None, None]
    w = torch.from_numpy(filt.copy()).to(dev)[None, None]
    h, wd = image.shape
    ok = True
    for tf32 in (False, True):
        torch.backends.cudnn.allow_tf32 = tf32
        what = f"tf32 {'on' if tf32 else 'off'}"
        out = F.conv2d(x, w, padding=r)
        torch.cuda.synchronize()
        passed = check(what, out[0, 0].cpu().numpy(), want, scale, tol)
        if not tf32:
            ok &= passed
        times = []
        start, end = torch.cuda.Event(enable_timing=True), torch.cuda.Event(enable_timing=True)
        for _ in range(RUNS):
            start.record()
            F.conv2d(x, w, padding=r)
            end.record()
            end.synchronize()
            times.append(start.elapsed_time(end))
        times.sort()
        mid = times[RUNS // 2]
        print(
            f"pytorch {what:<17} median {mid:8.3f} ms ({times[0]:.3f} to {times[-1]:.3f} over {RUNS} runs);"
            f" {h * wd / (mid * 1e-3) / 1e6:.0f} Mpixel/s"
        )
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
