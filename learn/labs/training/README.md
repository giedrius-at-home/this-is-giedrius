# The distributed training lab

The material of the lab "Average gradients by hand, then let DDP do it" in
the course "Distributed training". The lab lesson in Learn says what to
predict before each run and what to look for after it. Part one uses only
the Rust programs in this folder. Part two uses the three Python scripts
in this folder with PyTorch 2.15.0 on your laptops.

## Setting up

The Rust programs need Rust 1.85 or newer (`cargo`) and nothing else: no
crates are downloaded. Copy the folder out of the repository, so the work
is your own, and run everything from inside it:

```bash
cp -r learn/labs/training ~/training-lab
```

```bash
cd ~/training-lab
```

```bash
cargo build --release
```

Every program is run as `cargo run -q --release --bin <name> -- ...`;
`-q` keeps Cargo's own lines out of the output.

## The files

| File | What it is |
| --- | --- |
| `src/lib.rs` | What the programs share: the help desk's tickets made from a seed (24 words hashed into 64 counts, labelled by a fixed random "teacher"); the course's toy model, 64 inputs, 128 hidden units, 8 classes, 9 352 parameters, with its forward and backward pass written out; ranks that are threads of one process joined by TCP on 127.0.0.1, counting what they send, with an optional delay a million bytes and the time its sleeps really took; the ring and the binomial-tree all-reduce; half precision and bfloat16 emulated with integer operations on the bits |
| `src/bin/step.rs` | `step [--loader-ms MS] [--queue N]`: the training loop with each phase timed, the loader slowed by a sleep, or moved into its own thread |
| `src/bin/loader.rs` | `loader WORKERS [--spin]`: workers, a bounded queue and a "model" that takes a batch at a fixed rate |
| `src/bin/average.rs` | `average [--seed S] [--shards A,B,...] [--weighted]`: one process against ranks that all-reduce their mean gradients |
| `src/bin/allreduce.rs` | `allreduce ring\|tree --ranks P --floats N [--seed S]`: the messages and bytes each rank sent, beside the formulas |
| `src/bin/link.rs` | `link --delay-per-mb MS`: two ranks training over a link made slow, the step taken apart, the bytes rank 0 counted with the sleep they ask for (bytes × delay) and the time its sleeps really took, and the speed-up |
| `src/bin/resume.rs` | `resume --dir DIR [--stop-after K] [--forget-rng] [--step-ms MS]`: training that writes a checkpoint atomically every 50 steps and resumes from it |
| `src/bin/half.rs` | `half update W STEP TIMES` and `half grad G --scale S`: the lost update and the loss scale |
| `train.py` | part two: one process, a DataLoader with `--workers`, the step split into waiting for data and the rest, and the profiler's table |
| `train_ddp.py` | part two: DDP under `torchrun`, compute alone (`no_sync`) against a training step, a check that every rank holds rank 0's weights, and an optional checkpoint (`--ckpt`) |
| `amp.py` | part two, for a GPU: fp32 or fp16 with autocast and GradScaler, gradient accumulation (`--accum`), step time and peak memory |

`cargo test --release` checks the half conversions against every 16-bit
pattern, the backward pass against the slope of the loss, and that the
ring and the tree sum correctly and send exactly what the formulas say for
2 to 8 ranks.

Half precision is emulated: Rust has no stable 16-bit float type, so
`half` rounds an `f32` to the nearest binary16 or bfloat16 with integer
operations, as a GPU's conversion does.

## What was run where

Part one ran on the course's 2-core ARM server (Rust 1.99.1), with other
sessions busy on the same two cores, so its timings are about; its counts,
bits and fingerprints are not. `link` was run three times at each delay
with a load average of about 4.7: its speed-up went from 0.55 to 1.11 at
delay 0, so the lab compares the all-reduce's added time across delays,
which grew with the delay in every run and, against the mean at delay 0,
by more than bytes × delay in every run.

Part two was written from the documentation of PyTorch 2.15.0 and then run
on two of the learner's laptops, Ubuntu 26.04.1 with Python 3.14.4:
`laptopone` (Ryzen 7 5700U, 8 cores and 16 threads, Nvidia RTX 3050 Ti with
4 GB, driver 595.112.07), with `torch` 2.15.0+cu132 (CUDA 13.2) from PyPI
and NumPy 2.5.5 in a virtual environment made by `uv` 0.13.13 (5.3 GB), and
`laptoptwo` (i5-8265U, 4 cores and 8 threads; its MX150 is not supported by
PyTorch 2.15's CUDA wheels), with `torch` 2.15.0+cpu from PyTorch's CPU
index (0.9 GB). Everything the lab quotes came from those runs: the install
and `nvidia-smi`; `train.py` with 0, 4, 8, 16 and 32 workers on the GPU and
0, 2 and 4 on the CPU, with the profiler's table; `train_ddp.py` with one
and two ranks on laptopone's CPU and one on its GPU; two ranks across the
cable with Gloo; a run killed with Ctrl-C (SIGINT), resumed and compared
with one that was not; `amp.py` in fp32 and fp16, the doubling batch to
out of memory, and accumulation. The runs used a folder of another name
than `~/ddp-lab`, and the long ones were started in the background, which
changes none of the output. Lines added after the runs and not run on the
laptops in this form: the `mkdir -p ~/ddp-lab` and `cp` of the three
scripts on laptopone, the `ssh` and `scp` that put `train_ddp.py` on
laptoptwo over the cable, and `cd ~/ddp-lab && source .venv/bin/activate`
at the start of the tasks that need it. Timings are about, from one run each; the
sums of weights and the out-of-memory are not.

What the runs changed: `python3 -m venv` fails on Ubuntu 26.04 without
`python3.14-venv` (that needs `sudo apt`), so the lab makes the virtual
environment with `uv`, naming `--python 3.14`; torchvision was dropped (no
script uses it) and NumPy added (without it `import torch` warns).
`train.py` timed a full queue of batches with many workers, and now throws
away 8 steps for each worker; `train_ddp.py` diverged at a learning rate
of 0.05 (now 0.01), and its two ranks' lines ran into each other (now one
write a line); across the cable, `torchrun` with the same arguments on
both laptops did not start, because laptopone did not take 10.42.0.2 for
its own address, and laptopone's command adds `--rdzv-conf=is_host=1`.
Several predictions were corrected: on the GPU the loader rule asks for
29 workers (28.4 rounded up) and laptopone's 16 threads stop the gain near
16; accumulation's peak is the small batch's plus one copy of the
gradients; and fp32 runs out of memory at a batch of 32 768, which the
kept activations (about 64 KiB a sample) said would fit: the measured
peak grows by 96 KiB a sample.

## Nothing is left running

Every rank is a thread of one process, every socket is on 127.0.0.1 with a
port the system chooses (nothing to copy from one terminal to another),
and a rank gives up on any read or write that waits 10 s. The lab runs the
programs under `timeout 30` as a second guard. `resume` is meant to be
killed: it writes its checkpoint to `ckpt.tmp`, fsyncs it, renames it over
`ckpt` and fsyncs the directory, so a kill at any moment leaves a whole
checkpoint. It does not catch Ctrl-C (that needs a crate or `unsafe` code
in Rust); it does not need to.

## Cleaning up

```bash
cd ~ && rm -rf ~/training-lab
```

Part two, on each laptop: the folder with the scripts, the virtual
environment and the checkpoints (`ckpt.pt`, `full.pt`), then the wheels
`uv` downloaded, unless something else of yours uses its cache, and `uv`
itself if you installed it for this lab:

```bash
rm -rf ~/ddp-lab
```

```bash
uv cache clean
```

```bash
rm ~/.local/bin/uv ~/.local/bin/uvx
```

The installer also wrote `~/.local/bin/env` and `~/.local/bin/env.fish`,
which put `~/.local/bin` on the PATH, and added a line that runs `env` to
`~/.bashrc` and `~/.profile` (unless it was run with `UV_NO_MODIFY_PATH=1`).
Remove the two files, then find those lines and delete them in an editor:

```bash
rm ~/.local/bin/env ~/.local/bin/env.fish
```

```bash
grep -n 'local/bin/env' ~/.bashrc ~/.profile
```
