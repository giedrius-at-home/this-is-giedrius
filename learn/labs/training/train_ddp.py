"""Data-parallel training with DistributedDataParallel, under torchrun.

    torchrun --standalone --nnodes=1 --nproc-per-node=2 train_ddp.py

Every rank builds the same synthetic tickets and the same model. Each step
takes a global batch of BATCH x world tickets, chosen by the step's own
seed, and gives every rank a strided share, as DistributedSampler does.
Three phases:

1. compute only: forward and backward inside ddp.no_sync(), so nothing is
   all-reduced (and no optimiser step, since the ranks' gradients differ);
2. training: forward, backward with DDP's all-reduce, optimiser step, with
   a checkpoint every 20 steps if --ckpt is given (resumed from, if found);
3. the check: rank 0's weights are broadcast and every rank compares them
   with its own.

Ranks use the GPU, with NCCL, only when the machine has a GPU for each of
them (NCCL wants a GPU of its own for every process); otherwise the CPU,
with Gloo, and each rank gets an equal part of the cores. DEV=cpu forces
the CPU. Written for PyTorch 2.15.0 and run with it on laptopone and,
across the cable, laptoptwo; there the machine that hosts the rendezvous
needs --rdzv-conf=is_host=1 (the lab says why).
"""

import argparse
import os
import sys
import time

import torch
import torch.distributed as dist
from torch import nn
from torch.nn.parallel import DistributedDataParallel as DDP

TICKETS = 16384


def say(line):
    """One line in one write, so that two ranks' lines do not run together."""
    sys.stdout.write(line + "\n")
    sys.stdout.flush()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--batch", type=int, default=64, help="tickets a rank a step")
    ap.add_argument("--steps", type=int, default=60)
    ap.add_argument("--ckpt", default=None, help="checkpoint file (optional)")
    a = ap.parse_args()

    local, local_world = int(os.environ["LOCAL_RANK"]), int(os.environ["LOCAL_WORLD_SIZE"])
    cuda = (os.environ.get("DEV") != "cpu" and torch.cuda.is_available()
            and torch.cuda.device_count() >= local_world)
    if not cuda:
        torch.set_num_threads(max(1, (os.cpu_count() or 1) // local_world))
    dist.init_process_group("nccl" if cuda else "gloo")
    rank, world = dist.get_rank(), dist.get_world_size()
    dev = torch.device(f"cuda:{local}" if cuda else "cpu")
    if cuda:
        torch.cuda.set_device(dev)

    g = torch.Generator().manual_seed(1)  # the same tickets on every rank
    x = torch.randn(TICKETS, 1024, generator=g)
    y = x[:, :8].argmax(dim=1)

    torch.manual_seed(0)  # the same initial weights on every rank
    model = nn.Sequential(nn.Linear(1024, 4096), nn.ReLU(), nn.Linear(4096, 8)).to(dev)
    opt = torch.optim.SGD(model.parameters(), lr=0.01, momentum=0.9)  # at 0.05 the loss climbed
    start = 0
    if a.ckpt and os.path.exists(a.ckpt):
        ck = torch.load(a.ckpt, map_location=dev, weights_only=True)
        model.load_state_dict(ck["model"])
        opt.load_state_dict(ck["optimizer"])
        start = ck["step"]
    ddp = DDP(model, device_ids=[local] if cuda else None)
    loss_fn = nn.CrossEntropyLoss()
    params = sum(p.numel() for p in model.parameters())
    if rank == 0:
        say(f"{world} ranks, {'cuda with nccl' if cuda else 'cpu with gloo'}, "
              f"{torch.get_num_threads()} threads a rank; {params} parameters, "
              f"{params * 4 / 2**20:.1f} MiB of fp32 gradient; batch {a.batch} a rank"
              + (f"; resumed at step {start}" if start else ""))

    def my_share(step):  # this rank's tickets for global step `step`
        order = torch.randperm(TICKETS, generator=torch.Generator().manual_seed(step))
        idx = order[: a.batch * world][rank::world]
        return x[idx].to(dev), y[idx].to(dev)

    def sync():
        if cuda:
            torch.cuda.synchronize()

    # 1. Compute only: no all-reduce.
    times = []
    for step in range(15):
        xb, yb = my_share(step)
        sync()
        t = time.perf_counter()
        with ddp.no_sync():
            loss_fn(ddp(xb), yb).backward()  # the forward pass inside, as the page says
        sync()
        times.append(time.perf_counter() - t)
        opt.zero_grad()
    compute = sum(times[5:]) / 10

    # 2. Training: the all-reduce in every backward.
    times, loss = [], torch.tensor(float("nan"))
    for step in range(start, a.steps):
        xb, yb = my_share(step)
        sync()
        t = time.perf_counter()
        loss = loss_fn(ddp(xb), yb)
        opt.zero_grad()
        loss.backward()  # gradients averaged across ranks here
        opt.step()
        sync()
        times.append(time.perf_counter() - t)
        if a.ckpt and (step + 1) % 20 == 0:
            if rank == 0:  # one writer: every rank holds the same state
                ck = {"model": ddp.module.state_dict(), "optimizer": opt.state_dict(),
                      "step": step + 1}
                torch.save(ck, a.ckpt + ".tmp")
                with open(a.ckpt + ".tmp", "rb") as f:
                    os.fsync(f.fileno())
                os.replace(a.ckpt + ".tmp", a.ckpt)
                say(f"step {step + 1}: checkpoint written")
            dist.barrier()  # nobody runs ahead of the file
    if len(times) > 5:
        full = sum(times[5:]) / len(times[5:])
        say(f"rank {rank}: compute only {compute * 1e3:.1f} ms, a training step "
              f"{full * 1e3:.1f} ms: the all-reduce and the update about "
              f"{100 * (1 - compute / full):.0f}% of it")

    # 3. The check: do all ranks hold the same weights, bit for bit?
    flat = torch.cat([p.detach().flatten() for p in model.parameters()])
    ref = flat.clone()
    dist.broadcast(ref, src=0)
    total = flat.double().sum().item()
    say(f"rank {rank}: step {a.steps}, loss {loss.item():.4f}, sum of weights "
          f"{total:.17g}, equal to rank 0's: {torch.equal(flat, ref)}")
    dist.destroy_process_group()


if __name__ == "__main__":
    main()
