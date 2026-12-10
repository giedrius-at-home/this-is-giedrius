# grad-average

The build of the course *Distributed training*: data-parallel training
written by hand, from the training loop to ranks that all-reduce their
gradients over TCP, checkpoint and resume to the bit, and exchange in half
precision; then the same model under PyTorch's `DistributedDataParallel`
on your laptops.

- **The training loop**: mini-batches from a seeded order, SGD with
  momentum, every bit of the weights fixed for a seed.
- **A distributed sampler**: PyTorch's `DistributedSampler`, each rank an
  equal share of every epoch, padded, reshuffled by epoch.
- **Gradient averaging**: replicas in one process, averaged plainly or
  weighted by count, equal to one process with the R-fold batch under a
  fixed order of additions.
- **All-reduce**: through one rank, by a binomial tree and by a ring
  (scatter-reduce and all-gather on chunks), over in-memory channels and
  over TCP on 127.0.0.1, every message and byte counted.
- **Ranks that train together**: threads, each with its replica, its
  shard and its transport, the same bits on every rank after every step.
- **Checkpoints**: the whole state in one file, written atomically, a
  resume equal to the uninterrupted run bit for bit, damage refused with
  a typed error.
- **Mixed precision and accumulation**: a half-precision exchange with a
  loss scale and GradScaler's rule, and k micro-batches that are one
  batch k times larger.

**The model is given**, in `src/model.rs`: the lab's two-layer perceptron,
64 word counts of a help-desk ticket, 128 hidden units, 8 classes, 9 352
parameters in one flat `Vec<f32>`, with its forward and backward pass
written out and a gradient check against finite differences
(`cargo test --lib`). So are its data, the tickets made from their numbers
by a seeded generator (`src/rng.rs`), half precision emulated on the bits
(`src/half.rs`), the transport trait with in-memory channels and counters
(`src/transport.rs`), and a run's settings and state (`src/config.rs`).
The model is not the subject: it is there so that the gradients you
average are real ones.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body you write is a `todo!`. The tests in
`tests/` are the specification. There are no dependencies, and the crate
forbids `unsafe`.

## Start

1. Copy this folder into a new repository of your own. The finished
   build is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   cp -r learn/builds/grad-average ~/code/grad-average
   cd ~/code/grad-average
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_training
   ```

3. Open `src/train.rs` and `tests/m1_training.rs` side by side, and make
   the tests pass one at a time. To read the interface as pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.85 or later (`rustup update`).

Near the top of `src/lib.rs` an `#![allow(…)]` line is there because the
parameters and imports of a `todo!()` body are unused. Delete it when
the last `todo!` is gone. `Tcp` comes without fields: a comment says what
it must hold. Write private helpers wherever you like.

The given files need no changes: `src/model.rs`, `src/rng.rs`,
`src/half.rs`, `src/transport.rs`, `src/config.rs`, `src/main.rs` (the
program that takes the measurements) and `tickets.py`. The one Python
file you finish is `train_ddp.py`, at the end.

## The rules

- **Write it yourself.** No copying from PyTorch, Horovod, the course's
  lab or another trainer, and no asking an assistant to write the code.
  Ask it to explain an error message or a piece of Rust, the way you would
  ask a colleague. A build you did not write teaches you nothing and is
  worth nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the documentation
  again, then the test's comment.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Predict, then measure, and write both down** in the app as you go.

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. The training loop.** `cargo test --test m1_training`

`src/train.rs`: `Sgd` with momentum as `torch.optim.SGD` computes it,
`epoch_order` from seed + epoch, batches with a short last one or none,
`take_batches` with all `config.accumulate` micro-batches of a step,
across the end of an epoch (accumulation is written here, once; milestone
7 checks what it makes), `gradient_sum` and `batch_gradient` in their
documented order of additions, and `Trainer`. The tests fix the weights
after 20 and 30 steps to the bit.

**2. The distributed sampler.** `cargo test --test m2_sampler`

`DistributedSampler` in `src/shard.rs`: the count, the padding with the
first indices (or the list repeated when it is shorter than the padding),
the cut with `drop_last`, and the stride. For every size from 1 to 40 on
1 to 9 ranks the shares, read back in turn, must give the list PyTorch
2.15.0's `__iter__` deals out: the epoch's order read round and round to
R × ⌈n/R⌉, or cut to R × ⌊n/R⌋.

**3. Gradient averaging.** `cargo test --test m3_averaging`

`average`, `Replica` and `data_parallel_step` in `src/average.rs`: the
lesson's shards of 100, 100, 100 and 20, the plain mean against the
weighted one, the order of the additions, and R replicas equal to one
process with the R-fold batch, bit for bit.

**4. All-reduce.** `cargo test --test m4_allreduce`

`all_reduce` in `src/allreduce.rs`, through one rank, by the binomial tree
and by the ring, and `Tcp` in `src/tcp.rs`. The lab's mesh showed you
connections on 127.0.0.1 and the ring's chunks; what is new here is a
writer thread a link so that a send never waits, the counters, the
framing of bytes, the wire's rounding (a group of one rounds too), and
timeouts on every socket. The tests fix every rank's sum to the bit in
each algorithm's order, and every rank's messages and bytes; the lesson's
megabyte on 4 and 8 ranks; TCP equal to the channels; a ring of 1 MB
messages over TCP that must not deadlock; `TCP_NODELAY` and both
timeouts on every link; and a partner that stays connected and sends
nothing, which must be a `TimedOut` (on a mesh from `tcp_mesh_with_limit`
with a limit of 300 ms), not a hang.

**5. Ranks that train together.** `cargo test --test m5_ddp`

`Rank` and `train` in `src/ddp.rs`, with a plain `all_reduce` of the
sums in f32: `exchange` and `update_scale` come in milestone 7, and
`src/ddp.rs` lists the step with both. The tests: the same bits on every
rank after every step; through one rank, exactly milestone 3's one
process; padded shares and short batches weighted by their count; TCP
equal to the channels; one gradient, 37 408 bytes, all-reduced a step;
and a rank whose link breaks makes `train` return its error, never a
shorter run.

**6. Checkpoints and an exact resume.** `cargo test --test m6_checkpoint`

`src/checkpoint.rs`: the file's layout, every kind of damage refused in a
stated order (a length error gives the whole file's length the header
promises, 74 880 bytes, not the payload's), a save that replaces the file
in one step, and a run stopped after any of nine steps and resumed that
ends with the bits of the run that was not stopped, on one rank and on
three.

**7. Mixed precision and accumulation.** `cargo test --test m7_precision`

`exchange` and `update_scale` in `src/precision.rs`, then `Rank::step`
calls them in place of milestone 5's all-reduce. Accumulation needs no
new code: `take_batches` has taken the micro-batches since milestone 1,
and here the tests check what they make. The tests: gradients that
vanish in half precision and come back with a scale applied before the
conversion; an overflow on one rank that every rank skips, and +∞ and −∞
from two ranks that sum to NaN; GradScaler's rule; half the bytes; four
micro-batches equal to one batch of four times the size; one exchange a
step; the scaler's state saved and resumed, also from a save with good
steps counted; and the program run once with every flag it documents.

## Conventions

- **The same bits.** Rust never reorders or fuses float operations, and
  the model's `exp` and `ln` use only + − × ÷, so two computations that do
  the same operations in the same order give the same bits on every
  machine. Every rule that decides an order is in the documentation of
  the function it belongs to: the running sum of `gradient_sum`, the parts
  of `batch_gradient`, the replica order of `average`, each algorithm's
  grouping in `allreduce.rs`, the order of `exchange`.
- **Counting.** A call of `send` is one message; its bytes are its
  payload's, 4 a value in f32 and 2 in half, without any framing.
- **Threads, not processes.** Ranks are threads of one process, joined by
  channels or by TCP on 127.0.0.1 on ports the system chooses: nothing to
  start by hand, nothing left running.
- **Steps.** A step is an optimiser step (or one skipped for an infinity);
  with accumulation it takes k micro-batches. `State` says where the next
  batch comes from, so a run resumed from it goes on exactly.

## How the tests are written

No test reads a clock. Every test that runs ranks runs them on threads
under a limit of 30 seconds (`within` in `tests/common/mod.rs`), and a
rank waits at most 10 s for a message (`LINK_LIMIT`; 300 ms on the one
mesh that tests the timeout), so a deadlock fails the test with a message
instead of hanging the run. Checkpoint tests write
into folders under `target`. The whole suite takes some seconds: the
crate builds its tests with optimisation level 1 (`Cargo.toml`), which
keeps every float operation as written.

Where a test fixes bits, it either computes the expected value by the
documented rule from the given model, or compares two of your functions
that the documentation says must agree (four ranks against one process,
a resumed run against an uninterrupted one). Two fingerprints in
milestone 1 are the reference's: with every rule kept, they are yours.

## Where it is simpler than PyTorch

- **The all-reduce.** PyTorch's DDP all-reduces buckets of gradients
  (25 MiB by default) while the backward pass is still running, so the
  communication hides behind the computation (*Data parallelism:
  averaging gradients*); here the whole gradient goes in one all-reduce
  after the backward pass. NCCL chooses between ring and tree by size
  and topology and splits a ring into channels; here you choose.
- **The loss.** DDP averages gradients and never the loss; neither does
  this. DDP divides by the number of ranks; here the sums travel and are
  divided by the global count, which is the lesson's weighting and the
  same thing when the shards are equal, as the sampler makes them.
- **Mixed precision.** PyTorch's autocast runs the forward and backward
  pass in half precision and keeps fp32 master weights; here only the
  exchange is half, which shows the loss scale's job (keeping small
  gradients above zero) and halves the bytes, without a GPU.
- **Checkpoints.** `torch.save` of a dictionary of state dicts, written by
  rank 0; here a format of your own, which is what lets you check every
  byte. Saving every step's state at a step boundary is the same rule.

## The program

`src/main.rs` comes with the starter and needs no changes: it stands on
your library, and each command works once the milestones it uses pass.
Build it with `--release` for every measurement:

```bash
cargo build --release
alias ga=target/release/grad-average
```

**Train**, on 4 ranks over TCP, stopped after step 120 as if killed, then
resumed, then run without a stop to compare (the first two commands share
the folder `run`; start with it absent or empty):

```bash
ga train --ranks 4 --transport tcp --steps 200 --checkpoint run --every 50 --stop-after 120
```

```bash
ga train --ranks 4 --transport tcp --steps 200 --checkpoint run --every 50
```

```bash
ga train --ranks 4 --steps 200
```

The first run stops after step 120 having saved at step 100; the second prints `resumed at step 100 from run` and goes on from there. Its weights line must be the third run's, to the bit. On the course's server both printed:

```text
after step 200: loss on all 4096 tickets 0.2028, 95.7% right
rank 0: weights be7a9ced029f06ab, sent 600 messages, 5611200 bytes
```

(the third with 1200 messages, 11222400 bytes: it took all 200 steps).

The comment at the top of `src/main.rs` lists every flag. `--half`,
`--scale`, `--growth` and `--accumulate` take milestone 7's settings.

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why. A prediction that was wrong and an
explanation of why is worth more than a right one.

**Ring against tree.** The bytes each rank sends to all-reduce the
model's gradient, 9 352 values, 37 408 bytes, at 2, 4 and 8 ranks:

```bash
ga bytes --ranks 2,4,8
```

Predict every "busiest rank sent" from the formulas of *All-reduce and
the network under it* before you run it. The measure is the tree's
busiest rank over the ring's at 8 ranks. These are counts, the same on
every machine; the course's server printed:

```text
all-reduce of 9352 f32 values, n = 37408 bytes; what each rank sent, counted by its transport
ranks  algorithm  busiest rank sent  formula     all ranks sent  formula     messages of the busiest  right
    2  one rank               37408       37408           74816       74816                        1  true
    2  tree                   37408       37408           74816       74816                        1  true
    2  ring                   37408       37408           74816       74816                        2  true
    4  one rank              112224      112224          224448      224448                        3  true
    4  tree                   74816       74816          224448      224448                        2  true
    4  ring                   56112       56112          224448      224448                        6  true
    8  one rank              261856      261856          523712      523712                        7  true
    8  tree                  112224      112224          523712      523712                        3  true
    8  ring                   65464       65464          523712      523712                       14  true
formulas: one rank (P - 1)n, tree ceil(log2 P)n, ring 2(P - 1)n/P; all ranks 2(P - 1)n
```

At 8 ranks the tree's root sends 112 224 bytes, three whole gradients, and every rank of the ring 65 464, 1.75 of one: the tree's busiest rank sends 1.71 times as much. All three send 523 712 bytes in all; the ring spreads them evenly, with 14 messages a rank where the tree has 3, which is why a small message goes faster by the tree.

**The link.** One rank on a global batch of 512 against two ranks of
256 over TCP slowed by a delay a million bytes: 0, the line rate of
gigabit Ethernet (8 ms) and ten times slower (80):

```bash
ga link --ranks 2 --delay-per-mb 0,8,80
```

Predict before you run it: the bytes rank 0 sends a step (its counters
show them exactly); the time 80 ms a million bytes must add to a step,
bytes × delay; and the delay from which two ranks are slower than one,
counting only the delay: (one rank's step − a batch of 256 computed
alone) ÷ the millions of bytes a step, which the program works out from
your own two compute times. The measure is what the delay of 80 adds to
a step (the step at 80 minus the step at 0) over bytes × delay. Run it
several times: one run says little. The course's server printed, about,
on two shared cores (yours will differ), the first of five runs of the
release build:

```text
9352 parameters, 37408 bytes of f32 gradient; a global batch of 512; 2 ranks over TCP with the ring, 37408 bytes a rank a step by the formula
1 rank, batch 512: 3.71 ms a step; a batch of 256 computed alone: 1.65 ms; counting only the delay, 2 ranks are slower than 1 from (3.71 - 1.65) / 0.037408 = 55.1 ms a million bytes
delay 0 ms a million bytes: rank 0 sent 37408 bytes a step, bytes x delay 0.000 ms; its sends took 1.538 ms, sleeps included, its receives 0.187 ms; 2 ranks 3.95 ms a step; speed-up over 1 rank 0.94
delay 8 ms a million bytes: rank 0 sent 37408 bytes a step, bytes x delay 0.299 ms; its sends took 1.780 ms, sleeps included, its receives 0.154 ms; 2 ranks 4.22 ms a step, +0.27 ms against delay 0; speed-up over 1 rank 0.88
delay 80 ms a million bytes: rank 0 sent 37408 bytes a step, bytes x delay 2.993 ms; its sends took 3.909 ms, sleeps included, its receives 0.392 ms; 2 ranks 7.07 ms a step, +3.12 ms against delay 0; speed-up over 1 rank 0.53
```

What held in all ten runs, two series of five with a load average of 1.5 to 2.0: rank 0 counted 37 408 bytes a step, the n of a ring of two. Its sends took longer than the sleep their bytes ask for, at every delay: 1.51 to 2.74 ms a step at 8 (0.30 asked) and 3.91 to 5.11 at 80 (2.99 asked). A sleep never lasts less than asked, and even with no delay the sends took 0.63 to 1.74 ms a step: each hands its frame to a writer thread, and on two busy cores the thread that is woken may take the core (the likely reason; the program does not time the wake-ups). The step at 80 was 2.99 to 4.35 ms longer than at 0: the delay adds its bytes × delay, about, and on a loaded machine more. That ratio, 1.00 to 1.45 here, is the measure.

What did not hold is the speed-up: 0.84 to 1.29 with no delay, 0.52 to 1.13 at 8, 0.45 to 0.60 at 80. Two ranks and their writer threads on two shared cores may be slower than one rank at any delay, as in the run above: the speed-up tells you about the machine, the added time about the link. The break-even delay, counting only the delay, is the program's formula from your own two compute times: 47 to 55 ms a million bytes in eight runs here, 81 in one, and in one, where the batch of 256 alone took as long as the batch of 512, none at all. Past it two ranks lose on any machine; below it they win only if the fixed costs leave room, which on a laptop's free cores they may.

**DDP on your laptops** (not run by any test, and never on the course's
server). Write `train_ddp.py`'s five DDP lines from PyTorch 2.15.0's
documentation (`torch.distributed.init_process_group`,
`torch.utils.data.distributed.DistributedSampler` and its `set_epoch`,
`torch.nn.parallel.DistributedDataParallel`, which on the GPU takes
`device_ids`, the one device of this rank,
`torch.distributed.destroy_process_group`). Then, on laptopone, clone your
repository and make the environment as the lab did, inside the build's
folder (`.gitignore` already leaves out `.venv/`, `run/` and
`__pycache__/`):

```bash
cd ~/code/grad-average
```

```bash
uv venv --python 3.14
```

```bash
source .venv/bin/activate
```

```bash
uv pip install torch==2.15.0 numpy
```

First check that Python makes your tickets, the same classes as the Rust
program. Run this where you build the Rust part: it needs your release
build, and `tickets.py` only Python's standard library. On a laptop
without Rust, run `python3 tickets.py 4096` alone and compare its line
with the one the release build printed on your other machine: the tickets
are the same everywhere.

```bash
python3 tickets.py 4096 && target/release/grad-average tickets --tickets 4096
```

Then one rank and two, on the CPU:

```bash
DEV=cpu torchrun --standalone --nnodes=1 --nproc-per-node=1 train_ddp.py
```

```bash
DEV=cpu torchrun --standalone --nnodes=1 --nproc-per-node=2 train_ddp.py
```

The measure is the tickets a second with two processes over one. Predict
it first from the lab's numbers, bearing in mind the sizes: the lab's
model had 4.2 million parameters, this one 9 352 (37 408 bytes a step);
`--hidden 4096` makes it 299 016 (1.2 MB a step, 32 times this model's,
still 14 times fewer than the lab's). The learning rate is the Rust
build's, 0.05; the lab's larger model diverged at 0.05 and used 0.01, and
at `--hidden 4096` this script has not been run: if the loss climbs, add
`--lr 0.01`. Run both again with `--profile` and keep rank 0's table for
the write-up.

**Across the cable.** laptoptwo makes the same environment in its clone
with the CPU build (`uv pip install torch==2.15.0 --index-url
https://download.pytorch.org/whl/cpu`, then `uv pip install numpy`). As
in the lab, laptopone hosts the rendezvous and needs `--rdzv-conf=is_host=1`
because it does not take the cable's address for its own; use the
interface names `ip -brief address` gives you. On laptopone:

```bash
DEV=cpu GLOO_SOCKET_IFNAME=enp3s0 torchrun --nnodes=2 --nproc-per-node=1 --rdzv-id=ga1 --rdzv-backend=c10d --rdzv-endpoint=10.42.0.2:29400 --rdzv-conf=is_host=1 train_ddp.py
```

and on laptoptwo:

```bash
DEV=cpu GLOO_SOCKET_IFNAME=enp2s0f1 torchrun --nnodes=2 --nproc-per-node=1 --rdzv-id=ga1 --rdzv-backend=c10d --rdzv-endpoint=10.42.0.2:29400 train_ddp.py
```

The measure is the tickets a second of the two laptops over laptopone's
one rank. Predict the all-reduce's share from 37 408 bytes a step and the
cable's 941 Mbit/s before you look; then do it again with `--hidden 4096`
(and `--lr 0.01` if you needed it) and find the wall (*Reading a scaling
curve and finding the wall*).

None of this part has been run as written here: the lab's runs on the
same laptops are what it stands on.

## Publishing

When all seven pass, push the repository and write its README for a
stranger:

- what it is and what it is not (a toy model, real data parallelism);
- one step of the ring drawn for 4 ranks: who sends which chunk, and
  where each chunk's sum is complete;
- the order of additions that makes 4 ranks equal to one process, and
  why the ring's bits differ from it;
- the checkpoint's layout and why the rename makes it safe;
- the four measurements, each with your prediction beside it and the
  machine it is from, and the scaling table and the profile from
  `train_ddp.py`;
- what PyTorch does that yours does not, from the list above.

Then enter its address in the app.
