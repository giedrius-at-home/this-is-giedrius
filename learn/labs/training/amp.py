"""Mixed precision and gradient accumulation on one GPU (laptopone).

    python3 amp.py fp32 --batch 8192
    python3 amp.py fp16 --batch 8192
    python3 amp.py fp32 --batch 8192 --accum 4

A wide multilayer perceptron trained with SGD on synthetic data made on the
GPU. With fp16 the forward pass and the loss run under torch.autocast and
the loss is scaled by a GradScaler; with fp32 both are switched off. Each
optimiser step takes --accum micro-batches of --batch, the loss of each
divided by --accum. It prints the time an optimiser step takes, the peak
memory held by tensors, and the scale; out of memory, it says so instead.
Written for PyTorch 2.15.0.
"""

import argparse
import time

import torch
from torch import nn


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=["fp32", "fp16"])
    ap.add_argument("--batch", type=int, default=8192)
    ap.add_argument("--accum", type=int, default=1)
    ap.add_argument("--steps", type=int, default=20)
    a = ap.parse_args()
    assert torch.cuda.is_available(), "this script is for a machine with a CUDA GPU"
    dev, half = "cuda", a.mode == "fp16"

    torch.manual_seed(0)
    model = nn.Sequential(
        nn.Linear(4096, 4096), nn.ReLU(), nn.Linear(4096, 4096), nn.ReLU(),
        nn.Linear(4096, 4096), nn.ReLU(), nn.Linear(4096, 8),
    ).to(dev)
    opt = torch.optim.SGD(model.parameters(), lr=0.01, momentum=0.9)
    scaler = torch.amp.GradScaler(dev, enabled=half)
    loss_fn = nn.CrossEntropyLoss()
    torch.cuda.reset_peak_memory_stats()

    def step():
        for _ in range(a.accum):
            x = torch.randn(a.batch, 4096, device=dev)
            y = x[:, :8].argmax(dim=1)
            with torch.autocast(device_type=dev, dtype=torch.float16, enabled=half):
                loss = loss_fn(model(x), y) / a.accum  # the mean over the whole batch
            scaler.scale(loss).backward()  # outside autocast
        scaler.step(opt)  # skips opt.step() if a gradient is inf or NaN
        scaler.update()
        opt.zero_grad()
        return loss

    try:
        for _ in range(3):  # warm-up, not timed
            step()
        torch.cuda.synchronize()
        t = time.perf_counter()
        for _ in range(a.steps):
            loss = step()
        torch.cuda.synchronize()
    except torch.cuda.OutOfMemoryError:
        print(f"{a.mode}, batch {a.batch} x {a.accum}: out of memory")
        return
    took = (time.perf_counter() - t) / a.steps
    print(f"{a.mode}, batch {a.batch} x {a.accum} = {a.batch * a.accum}: "
          f"{took * 1e3:.0f} ms an optimiser step, {a.batch * a.accum / took:.0f} samples/s; "
          f"peak {torch.cuda.max_memory_allocated() / 2**20:.0f} MiB; "
          f"loss {loss.item() * a.accum:.4f}; scale {scaler.get_scale():.0f}")


if __name__ == "__main__":
    main()
