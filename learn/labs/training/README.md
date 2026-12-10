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
| `src/lib.rs` | What the programs share: the help desk's tickets made from a seed (24 words hashed into 64 counts, labelled by a fixed random "teacher"); the course's toy model, 64 inputs, 128 hidden units, 8 classes, 9 352 parameters, with its forward and backward pass written out; ranks that are threads of one process joined by TCP on 127.0.0.1, counting what they send, with an optional delay a million bytes; the ring and the binomial-tree all-reduce; half precision and bfloat16 emulated with integer operations on the bits |
| `src/bin/step.rs` | `step [--loader-ms MS] [--queue N]`: the training loop with each phase timed, the loader slowed by a sleep, or moved into its own thread |
| `src/bin/loader.rs` | `loader WORKERS [--spin]`: workers, a bounded queue and a "model" that takes a batch at a fixed rate |
| `src/bin/average.rs` | `average [--shards A,B,...] [--weighted]`: one process against ranks that all-reduce their mean gradients |
| `src/bin/allreduce.rs` | `allreduce ring\|tree --ranks P --floats N`: the messages and bytes each rank sent, beside the formulas |
| `src/bin/link.rs` | `link --delay-per-mb MS`: two ranks training over a link made slow, the step taken apart, and the speed-up |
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
bits and fingerprints are not. Part two has NOT been run yet: the scripts
were written from the documentation of PyTorch 2.15.0, and the lab marks
every step of it that way, with no output shown. It is for `laptopone`
(Ryzen 7 5700U, RTX 3050 Ti with 4 GB), `laptoptwo` (i5-8265U; its MX150
is not supported by PyTorch 2.15's CUDA wheels, so it is a CPU machine
here) and `laptopthree` (no Nvidia GPU), all Ubuntu 26.04.1 with Python
3.14; laptopone and laptoptwo are joined by an Ethernet cable.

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

Part two, on each laptop: the folder with the virtual environment and the
checkpoint, and pip's cache of the wheels (unless something else of yours
uses it).

```bash
rm -rf ~/ddp-lab
```

```bash
rm -rf ~/.cache/pip
```
