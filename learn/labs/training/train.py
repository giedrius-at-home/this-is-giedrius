"""One process: a small model on synthetic tickets, fed by a DataLoader.

    python3 train.py --workers 0

Each ticket costs the loader some plain Python work (standing for reading
and tokenising it). The script times how long each step waited for its
batch and how long the rest took, then runs five more steps under
torch.profiler, whose schedule (wait=1, warmup=1, active=3) records the
last three, and prints the profiler's table. Written for PyTorch 2.15.0.
"""

import argparse
import time

import torch
from torch import nn
from torch.profiler import ProfilerActivity, profile, record_function, schedule
from torch.utils.data import DataLoader, Dataset


class Tickets(Dataset):
    """Ticket i: 1024 features from its own seed, a class from the features."""

    def __init__(self, n, cost):
        self.n, self.cost = n, cost

    def __len__(self):
        return self.n

    def __getitem__(self, i):
        h = i
        for _ in range(self.cost):  # the CPU cost of reading one ticket
            h = (h * 1103515245 + 12345) & 0x7FFFFFFF
        x = torch.randn(1024, generator=torch.Generator().manual_seed(i))
        return x, int(x[:8].argmax())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--workers", type=int, default=0)
    ap.add_argument("--batch", type=int, default=256)
    ap.add_argument("--cost", type=int, default=2000)
    ap.add_argument("--steps", type=int, default=100, help="steps timed")
    ap.add_argument("--cpu", action="store_true")
    a = ap.parse_args()
    dev = "cuda" if torch.cuda.is_available() and not a.cpu else "cpu"
    # Steps thrown away first: ten, and eight for each worker. The workers
    # queue up to two batches each (prefetch_factor) while the loop starts,
    # and a full queue drains slowly: timing it would time only the model.
    warm = 10 + 8 * a.workers

    torch.manual_seed(0)
    model = nn.Sequential(nn.Linear(1024, 4096), nn.ReLU(), nn.Linear(4096, 8)).to(dev)
    opt = torch.optim.SGD(model.parameters(), lr=0.05)
    loss_fn = nn.CrossEntropyLoss()
    loader = DataLoader(
        Tickets(a.batch * (warm + a.steps + 5), a.cost), batch_size=a.batch, shuffle=True,
        num_workers=a.workers, pin_memory=dev == "cuda",
    )

    def sync():
        if dev == "cuda":
            torch.cuda.synchronize()

    def train(x, y):
        x, y = x.to(dev, non_blocking=True), y.to(dev, non_blocking=True)
        loss = loss_fn(model(x), y)
        opt.zero_grad()
        loss.backward()
        opt.step()
        return loss

    it = iter(loader)
    waited = rest = 0.0
    for k in range(warm + a.steps):
        t0 = time.perf_counter()
        x, y = next(it)  # the loader's part: waits only if no batch is ready
        t1 = time.perf_counter()
        train(x, y)
        sync()  # so that the GPU's work is counted in this step
        t2 = time.perf_counter()
        if k >= warm:
            waited += t1 - t0
            rest += t2 - t1
    n = a.steps
    step = (waited + rest) / n
    print(f"{dev}, workers {a.workers}, batch {a.batch}: {step * 1e3:.1f} ms a step, "
          f"{a.batch / step:.0f} samples/s; waiting for data {waited / n * 1e3:.1f} ms "
          f"({100 * waited / (waited + rest):.0f}%), the rest {rest / n * 1e3:.1f} ms")

    acts = [ProfilerActivity.CPU] + ([ProfilerActivity.CUDA] if dev == "cuda" else [])
    with profile(activities=acts, schedule=schedule(wait=1, warmup=1, active=3)) as prof:
        for _ in range(5):
            with record_function("next_batch"):
                x, y = next(it)
            with record_function("train_step"):
                train(x, y)
            prof.step()
    print(prof.key_averages().table(sort_by="cpu_time_total", row_limit=12))


if __name__ == "__main__":
    main()
