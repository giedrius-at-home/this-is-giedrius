"""The build's model in PyTorch, trained data-parallel by DDP under torchrun.

    DEV=cpu torchrun --standalone --nnodes=1 --nproc-per-node=2 train_ddp.py

The same tickets as the Rust build (tickets.py makes them, exactly), the
same model (64 counts, --hidden units, 8 classes; 9 352 parameters at 128,
299 016 at 4096), the same optimiser (SGD, learning rate --lr, 0.05 as in
the Rust build, momentum 0.9) and the same sampler: DistributedSampler
with set_epoch, each rank a batch of --batch. The lab's train_ddp.py
diverged at 0.05 on its larger model and uses 0.01; at --hidden 4096 this
one has not been run: if its loss climbs, pass --lr 0.01.
Five lines are marked "the DDP line": in the starter each is a todo() for
you to write from PyTorch 2.15.0's documentation. They do what your Rust
ranks do by hand.

Three phases, as the lab's train_ddp.py:

1. compute only: forward and backward inside ddp.no_sync(), so nothing is
   all-reduced (and no optimiser step, since the ranks' gradients differ);
2. training for --epochs epochs, every step timed, with a profile of five
   steps on rank 0 if --profile is given;
3. the check: rank 0's weights are broadcast and every rank compares them
   with its own, bit for bit.

Ranks use the GPU, with NCCL, only when the machine has a GPU for each of
them (NCCL wants a GPU of its own for every process); otherwise the CPU,
with Gloo, and each rank gets an equal part of the cores. DEV=cpu forces
the CPU. Written for PyTorch 2.15.0. No test of the build runs it.
"""

import argparse
import os
import sys
import time

import torch
import torch.distributed as dist
from torch import nn
from torch.nn.parallel import DistributedDataParallel as DDP
from torch.utils.data import DataLoader, TensorDataset
from torch.utils.data.distributed import DistributedSampler

from tickets import tickets


def say(line):
    """One line in one write, so that two ranks' lines do not run together."""
    sys.stdout.write(line + "\n")
    sys.stdout.flush()


def todo(what):
    """A DDP line for you to write."""
    raise NotImplementedError(f"train_ddp.py: write the DDP line: {what}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--tickets", type=int, default=16384)
    ap.add_argument("--batch", type=int, default=64, help="tickets a rank a step")
    ap.add_argument("--hidden", type=int, default=128, help="128 is the build's model")
    ap.add_argument("--lr", type=float, default=0.05, help="0.05 is the Rust build's")
    ap.add_argument("--epochs", type=int, default=2)
    ap.add_argument("--profile", action="store_true", help="profile five steps on rank 0")
    a = ap.parse_args()

    local, local_world = int(os.environ["LOCAL_RANK"]), int(os.environ["LOCAL_WORLD_SIZE"])
    cuda = (os.environ.get("DEV") != "cpu" and torch.cuda.is_available()
            and torch.cuda.device_count() >= local_world)
    if not cuda:
        torch.set_num_threads(max(1, (os.cpu_count() or 1) // local_world))
    todo("join the process group: NCCL on the GPU, Gloo on the CPU")  # the DDP line: join the group
    rank, world = dist.get_rank(), dist.get_world_size()
    dev = torch.device(f"cuda:{local}" if cuda else "cpu")
    if cuda:
        torch.cuda.set_device(dev)

    rows, labels = tickets(a.tickets)  # the same on every rank, from the numbers alone
    data = TensorDataset(torch.tensor(rows), torch.tensor(labels))
    sampler = todo("a DistributedSampler: each rank its share, shuffled with seed 0")  # the DDP line: each rank its share
    loader = DataLoader(data, batch_size=a.batch, sampler=sampler)

    torch.manual_seed(1)  # the same initial weights on every rank
    model = nn.Sequential(nn.Linear(64, a.hidden), nn.ReLU(), nn.Linear(a.hidden, 8)).to(dev)
    ddp = todo("wrap the model in DistributedDataParallel; on the GPU, with device_ids, the one device this rank uses")  # the DDP line: wrap the model
    opt = torch.optim.SGD(ddp.parameters(), lr=a.lr, momentum=0.9)
    loss_fn = nn.CrossEntropyLoss()
    params = sum(p.numel() for p in model.parameters())
    if rank == 0:
        say(f"{world} ranks, {'cuda with nccl' if cuda else 'cpu with gloo'}, "
            f"{torch.get_num_threads()} threads a rank; {params} parameters, "
            f"{params * 4} bytes of fp32 gradient; batch {a.batch} a rank, "
            f"{len(loader)} steps an epoch")

    def sync():
        if cuda:
            torch.cuda.synchronize()

    # 1. Compute only: no all-reduce.
    xb, yb = next(iter(loader))
    xb, yb = xb.to(dev), yb.to(dev)
    times = []
    for _ in range(15):
        sync()
        t = time.perf_counter()
        with ddp.no_sync():
            loss_fn(ddp(xb), yb).backward()  # the forward pass inside: no_sync's documentation says that otherwise gradients will still be synchronized
        sync()
        times.append(time.perf_counter() - t)
        opt.zero_grad()
    compute = sum(times[5:]) / 10

    # 2. Training: the all-reduce in every backward.
    times, loss, steps = [], torch.tensor(float("nan")), 0
    for epoch in range(a.epochs):
        todo("tell the sampler the epoch")  # the DDP line: a new order every epoch
        for xb, yb in loader:
            xb, yb = xb.to(dev), yb.to(dev)
            sync()
            t = time.perf_counter()
            loss = loss_fn(ddp(xb), yb)
            opt.zero_grad()
            loss.backward()  # gradients averaged across ranks here
            opt.step()
            sync()
            times.append(time.perf_counter() - t)
            steps += 1
    kept = times[5:] or times
    full = sum(kept) / len(kept)
    say(f"rank {rank}: {steps} steps, compute only {compute * 1e3:.2f} ms, a training step "
        f"{full * 1e3:.2f} ms, {a.batch * world / full:.0f} tickets a second in all; "
        f"the all-reduce and the update about {100 * (1 - compute / full):.0f}% of a step")

    if a.profile:
        # Every rank takes the five steps, since each backward all-reduces
        # with all of them; rank 0 prints its table.
        from torch.profiler import ProfilerActivity, profile
        acts = [ProfilerActivity.CPU] + ([ProfilerActivity.CUDA] if cuda else [])
        batches = iter(loader)
        with profile(activities=acts) as prof:
            for _ in range(5):
                xb, yb = next(batches)
                loss = loss_fn(ddp(xb.to(dev)), yb.to(dev))
                opt.zero_grad()
                loss.backward()
                opt.step()
        if rank == 0:
            say(prof.key_averages().table(sort_by="cpu_time_total", row_limit=12))

    # 3. The check: do all ranks hold the same weights, bit for bit?
    flat = torch.cat([p.detach().flatten() for p in model.parameters()])
    ref = flat.clone()
    dist.broadcast(ref, src=0)
    say(f"rank {rank}: epoch {a.epochs}, loss {loss.item():.4f}, sum of weights "
        f"{flat.double().sum().item():.17g}, equal to rank 0's: {torch.equal(flat, ref)}")
    todo("leave the process group")  # the DDP line: leave the group


if __name__ == "__main__":
    main()
