"""torchlab.py: part two's PyTorch steps, on one GPU.

    python torchlab.py matmul expected-1024.txt    torch.matmul on the lab's matrices, timed and checked
    python torchlab.py profile                     the profiler's table for the same product
    python torchlab.py copy                        256 MiB to the GPU from pageable and from pinned memory
    python torchlab.py autocast expected-1024.txt  the product with autocast off and on: speed and exactness
"""
import statistics, sys, time
import torch
from torch.profiler import ProfilerActivity, profile

dev = "cuda"
torch.backends.cuda.matmul.allow_tf32 = False    # plain float32 (PyTorch's default; said here to be sure)


def matrices(n):
    """A[i] = a(i)/32 and B[i] = b(i)/32 of the Rust lab's src/lib.rs, as float32 on the GPU."""
    i = torch.arange(n * n, dtype=torch.int64)
    a = ((i * 2654435761) >> 13) & 63
    b = ((i * 2246822519 + 374761393) >> 13) & 63
    as_float = lambda k: ((k - 32).to(torch.float32) / 32).reshape(n, n).to(dev)
    return as_float(a), as_float(b)


def check(c, path):
    """C against the expected file: its elements, row sums and column sums in units of 1/1024."""
    units = c.double().cpu() * 1024
    exact = units == units.round()
    k = units.round().to(torch.int64)
    rows, cols = k.sum(dim=1).tolist(), k.sum(dim=0).tolist()
    spots = rows_ok = cols_ok = spots_ok = 0
    for line in open(path):
        w = line.split()
        if w[0] == "at":
            spots += 1
            spots_ok += k[int(w[1]), int(w[2])].item() == int(w[3])
        elif w[0] == "row":
            rows_ok += rows[int(w[1])] == int(w[2])
        elif w[0] == "col":
            cols_ok += cols[int(w[1])] == int(w[2])
    n = c.shape[0]
    print(f"check against {path}: {spots_ok} of {spots} elements, {rows_ok} of {n} row sums, "
          f"{cols_ok} of {n} column sums equal; {(~exact).sum().item()} elements not a multiple of 1/1024")


def timed(f, flop, runs=9):
    """One warm-up, then `runs` timings with CUDA events: median, min, max in ms, and TFLOP/s."""
    f()
    torch.cuda.synchronize()
    t0, t1 = torch.cuda.Event(enable_timing=True), torch.cuda.Event(enable_timing=True)
    ms = []
    for _ in range(runs):
        t0.record(); f(); t1.record(); t1.synchronize()
        ms.append(t0.elapsed_time(t1))
    m = statistics.median(ms)
    return f"{m:.3f} ms (min {min(ms):.3f}, max {max(ms):.3f}), {flop / m / 1e9:.2f} TFLOP/s"


def main():
    what = sys.argv[1]
    print(torch.__version__, torch.version.cuda, torch.cuda.get_device_name(0))
    if what == "matmul":
        n = 1024
        a, b = matrices(n)
        print(f"torch.matmul, n = {n}, float32:", timed(lambda: torch.matmul(a, b), 2 * n**3))
        check(torch.matmul(a, b), sys.argv[2])
    elif what == "profile":
        a, b = matrices(1024)
        torch.matmul(a, b)
        torch.cuda.synchronize()
        with profile(activities=[ProfilerActivity.CPU, ProfilerActivity.CUDA]) as prof:
            for _ in range(5):
                torch.matmul(a, b)
            torch.cuda.synchronize()
        print(prof.key_averages().table(sort_by="cuda_time_total", row_limit=6))
    elif what == "copy":
        n = 256 * 2**20
        torch.ones(1, device=dev)                  # start CUDA before timing anything
        pageable = torch.ones(n, dtype=torch.uint8)
        pinned = torch.ones(n, dtype=torch.uint8).pin_memory()
        print("256 MiB host to device, median of 7, synchronised before and after each copy")
        for name, src in [("pageable", pageable), ("pinned", pinned), ("pageable", pageable), ("pinned", pinned)]:
            ts = []
            for _ in range(7):
                torch.cuda.synchronize()
                t = time.perf_counter()
                src.to(dev)
                torch.cuda.synchronize()
                ts.append(time.perf_counter() - t)
            m = statistics.median(ts)
            print(f"  {name:8s} {m * 1e3:7.2f} ms (min {min(ts) * 1e3:.2f}, max {max(ts) * 1e3:.2f}), {n / m / 1e9:.2f} GB/s")
    elif what == "autocast":
        for n in (1024, 4096):
            a, b = matrices(n)
            for on in (False, True):
                def f():
                    with torch.autocast("cuda", dtype=torch.float16, enabled=on):
                        return a @ b
                print(f"n = {n}, autocast {'on ' if on else 'off'}: {timed(f, 2 * n**3)}, out {f().dtype}")
                if n == 1024:
                    check(f(), sys.argv[2])
    else:
        print(__doc__)


main()
