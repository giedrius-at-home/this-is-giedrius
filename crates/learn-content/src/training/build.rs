//! The course's build: data-parallel training, by hand and then with DDP.
//!
//! The starter crate and its tests are in `learn/builds/grad-average`, and
//! a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/grad-average`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "ddp".to_owned(),
        title: "Data-parallel training, by hand and then with DDP".to_owned(),
        about: "Train one small model on many ranks yourself: a seeded training loop, PyTorch's distributed sampler, gradients averaged to the bit, all-reduce through one rank, by a tree and by a ring over channels and TCP with every byte counted, checkpoints that resume exactly, a half-precision exchange with a loss scale and accumulation, then the same model under PyTorch's DistributedDataParallel on your laptops and across the cable.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/grad-average".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "tree",
                "All-reducing the model's gradient of 9 352 values on 8 ranks: the bytes the tree's busiest rank sends over the ring's",
                "×",
                true,
            ),
            measure(
                "link",
                "A global batch of 512 on 2 ranks over TCP slowed by 80 ms a million bytes: what the delay adds to a step, over bytes × delay",
                "×",
                true,
            ),
            measure(
                "laptop",
                "train_ddp.py on laptopone's CPU: tickets a second with 2 processes over 1",
                "×",
                false,
            ),
            measure(
                "cable",
                "train_ddp.py on laptopone and laptoptwo across the cable: tickets a second over laptopone's 1 process",
                "×",
                false,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write by hand what `DistributedDataParallel` does for you: every rank its share of the data, one gradient summed across ranks a step, the same weights everywhere to the bit, and a run that survives being killed.

**Data-parallel training** in Rust, with nothing but the standard library. The model is given: the lab's help-desk classifier made small, 64 word counts of a ticket, 128 hidden units and 8 classes, **9 352 parameters** in one flat vector, with its forward and backward pass written out and checked against finite differences, and its tickets made from their numbers by a seeded generator. Around it you write a **training loop** with SGD and momentum, PyTorch's **distributed sampler**, **gradient averaging** across replicas, the **all-reduce** through one rank, by a binomial tree and by a ring, over in-memory channels and over **TCP**, **ranks** that train together on threads, **checkpoints** that resume exactly, and a **half-precision exchange** with a loss scale, and **gradient accumulation**. Then you finish five lines of a PyTorch script that trains the same model under DDP on your laptops.

Ranks are threads of one process, so nothing has to be started by hand, and every message and byte a rank sends is counted. The model's `exp` and `ln` use only + − × ÷, so the same operations in the same order give the same bits on any machine: the tests can say that four ranks end with exactly the weights of one process with four times the batch, and that a run killed after any step and resumed ends with exactly the weights of the run that was not.

It is about 600 lines of Rust for you, in one crate with no dependencies, and 5 lines of Python.

**Why it is worth building**

Every large model is trained this way or by something built on it: replicas, shards of the data, an all-reduce of the gradient after the backward pass, a checkpoint every so often. After this build the words of a DDP script are code you wrote and numbers you predicted: what the sampler pads, why the loss of a rank is not the loss, what a ring sends and why its bits differ from a tree's, why a checkpoint must hold the momentum and the data's position, and what the loss scale is for.

Every lesson of the course but one has its place in it. *Where the time goes in a training step* is milestone 1 and the link measurement. *Data loading as the usual bottleneck* is milestone 2, its sampler. *Data parallelism: averaging gradients* is milestones 3 and 5. *All-reduce and the network under it* is milestone 4 and the bytes. *Checkpoints, restarts and preemption* is milestone 6. *Mixed precision and gradient accumulation* is milestone 7. *Reading a scaling curve and finding the wall* is the measurements on your laptops. The lab *Average gradients by hand, then let DDP do it* is where you saw this from outside; here you build it. *DDP, FSDP and DeepSpeed: what each splits* is the part left out: this build splits the data and nothing else.

**How to start**

The starter is in this repository, in `learn/builds/grad-average`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/grad-average ~/code/grad-average
```

```bash
cd ~/code/grad-average && git init && cargo test --test m1_training
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part; open `src/train.rs` beside `tests/m1_training.rs` and make the tests pass one at a time. The model (`src/model.rs`), the generator (`src/rng.rs`), half precision (`src/half.rs`), the transport trait with its channels and counters (`src/transport.rs`), a run's settings (`src/config.rs`), the program that takes the measurements (`src/main.rs`) and `tickets.py` are written for you. The starter's `README.md` has the rest: the conventions the tests fix, how to run the program, and how to take the measurements.

**The rules**

1. **Write it yourself.** Do not copy from PyTorch, Horovod, the course's lab or another trainer, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The four measurements come after milestone 7. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all seven pass, write its README for a stranger (what it is, one step of the ring drawn for 4 ranks, the order of additions that makes ranks equal one process, the checkpoint's layout, the measurements with your predictions beside them and the machine they are from, and what PyTorch does that yours does not), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**The tests say right, not fast**

No test asks how fast anything is, and none reads a clock. What they hold you to is the bits: of the weights after a number of steps, of every rank's sum in each algorithm's order, of a resumed run against one that was not stopped. Every test that runs ranks runs them on threads and fails after 30 seconds rather than hang the run, and a rank waits at most 10 seconds for a message. Sockets are on 127.0.0.1 only, on ports the system chooses. The whole suite takes a few seconds. No test runs `train_ddp.py`: PyTorch is on your laptops, not here.

**Where it is simpler than PyTorch**

The starter's `README.md` lists what PyTorch does differently. The largest difference is the overlap: DDP all-reduces buckets of 25 MiB while the backward pass is still running, so the network hides behind the computation; here the whole gradient goes in one all-reduce after the backward pass, and the link measurement shows what that costs. NCCL also chooses between ring and tree by itself, autocast runs the whole model in half precision with fp32 master weights where here only the exchange is half, and DDP divides by the number of ranks where here the sums travel and are divided by the global count.

**What to measure**

Measure with a release build on a machine that is doing nothing else, and note which machine. The program comes with the starter and stands on your library:

```bash
cargo build --release
```

```bash
target/release/grad-average bytes --ranks 2,4,8
```

The starter's `README.md` gives the commands for each of the four. Write each prediction down before you read what the course's server printed.

**Ring against tree.** The model's gradient, 9 352 values of 4 bytes, all-reduced on 2, 4 and 8 ranks. Predict from the formulas of *All-reduce and the network under it* what the busiest rank of each sends. These are counts, the same on every machine; the course's server printed:

```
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

**The link.** A global batch of 512, on one rank against two ranks of 256 over TCP slowed by 0, 8 (gigabit Ethernet's line rate) and 80 ms a million bytes. Predict before you run it: the bytes rank 0 sends a step, which its counters will show exactly; the time 80 ms a million bytes must add to a step, bytes × delay; and the delay from which two ranks are slower than one, counting only the delay: (one rank's step − a batch of 256 computed alone) ÷ the millions of bytes a step, which the program works out from your own two compute times. The course's server printed, about, on two shared cores (yours will differ), the first of five runs of the release build:

```
9352 parameters, 37408 bytes of f32 gradient; a global batch of 512; 2 ranks over TCP with the ring, 37408 bytes a rank a step by the formula
1 rank, batch 512: 3.71 ms a step; a batch of 256 computed alone: 1.65 ms; counting only the delay, 2 ranks are slower than 1 from (3.71 - 1.65) / 0.037408 = 55.1 ms a million bytes
delay 0 ms a million bytes: rank 0 sent 37408 bytes a step, bytes x delay 0.000 ms; its sends took 1.538 ms, sleeps included, its receives 0.187 ms; 2 ranks 3.95 ms a step; speed-up over 1 rank 0.94
delay 8 ms a million bytes: rank 0 sent 37408 bytes a step, bytes x delay 0.299 ms; its sends took 1.780 ms, sleeps included, its receives 0.154 ms; 2 ranks 4.22 ms a step, +0.27 ms against delay 0; speed-up over 1 rank 0.88
delay 80 ms a million bytes: rank 0 sent 37408 bytes a step, bytes x delay 2.993 ms; its sends took 3.909 ms, sleeps included, its receives 0.392 ms; 2 ranks 7.07 ms a step, +3.12 ms against delay 0; speed-up over 1 rank 0.53
```

What held in all ten runs, two series of five with a load average of 1.5 to 2.0: rank 0 counted 37 408 bytes a step, the n of a ring of two. Its sends took longer than the sleep their bytes ask for, at every delay: 1.51 to 2.74 ms a step at 8 (0.30 asked) and 3.91 to 5.11 at 80 (2.99 asked). A sleep never lasts less than asked, and even with no delay the sends took 0.63 to 1.74 ms a step: each hands its frame to a writer thread, and on two busy cores the thread that is woken may take the core (the likely reason; the program does not time the wake-ups). The step at 80 was 2.99 to 4.35 ms longer than at 0: the delay adds its bytes × delay, about, and on a loaded machine more. That ratio, 1.00 to 1.45 here, is the measure.

What did not hold is the speed-up: 0.84 to 1.29 with no delay, 0.52 to 1.13 at 8, 0.45 to 0.60 at 80. Two ranks and their writer threads on two shared cores may be slower than one rank at any delay, as in the run above: the speed-up tells you about the machine, the added time about the link. The break-even delay, counting only the delay, is the program's formula from your own two compute times: 47 to 55 ms a million bytes in eight runs here, 81 in one, and in one, where the batch of 256 alone took as long as the batch of 512, none at all. Past it two ranks lose on any machine; below it they win only if the fixed costs leave room, which on a laptop's free cores they may.

**DDP on laptopone** and **across the cable** are measured only on your laptops: `train_ddp.py` once you have written its five DDP lines, on one process and on two on laptopone's CPU, then on laptopone and laptoptwo joined by the cable, as in the lab. Predict each from the lab's numbers first: the lab's model had 4.2 million parameters, this one 9 352, so a step sends about 450 times fewer bytes.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_training",
            "The training loop",
            "Write `Sgd`, `epoch_order`, `batches_in_epoch`, `batch_positions`, `take_batches`, `gradient_sum`, `batch_gradient` and `Trainer` in `src/train.rs`. SGD with momentum is `torch.optim.SGD`'s rule: v = μ·v + g, then w = w − lr·v. Every epoch has its own order, a permutation from seed + epoch; its last batch is short, or dropped with `drop_last`. `take_batches` takes all of a step's `accumulate` micro-batches, one after another, across the end of an epoch if need be: accumulation is written here, once, and milestone 7 only checks what it makes. A gradient is the running sum over a batch's tickets in the order given; a batch cut into P strided parts adds the parts' sums in order from part 0's, then divides once by the whole count.

The tests check the rule by hand, the walk through epochs, three micro-batches that run into the next epoch, a short last batch divided by its own size, the loss falling, and the weights after 20 and 30 steps fixed to the bit by two fingerprints.

Afterwards you have a training loop whose every bit is fixed for a seed. This is *Where the time goes in a training step*.",
        ),
        milestone(
            "m2_sampler",
            "The distributed sampler",
            "Write `DistributedSampler` in `src/shard.rs`, PyTorch 2.15.0's: each of R ranks gets ⌈n/R⌉ indices of an epoch (⌊n/R⌋ with `drop_last`), the list is padded to R times that with its own first indices, and rank r takes every R-th from r. The order is reshuffled by epoch, as `set_epoch` does.

The tests take the lesson's 10 tickets on 4 ranks, padded to 12; then every size from 1 to 40 on 1 to 9 ranks, whose shares read back in turn must give the list PyTorch's `__iter__` deals out (the epoch's order read round and round to R·⌈n/R⌉, or cut to R·⌊n/R⌋); fewer tickets than ranks; and a new order every epoch.

Afterwards you can say what each rank reads and which tickets count twice. This is *Data loading as the usual bottleneck*.",
        ),
        milestone(
            "m3_averaging",
            "Gradient averaging",
            "Write `average`, `mean_loss`, `Replica` and `data_parallel_step` in `src/average.rs`. Replicas in one process, each with its shard, compute gradient sums; averaged **by count**, the sums are added in replica order and divided once by all the tickets; averaged **plainly**, each replica's mean is added and the total divided by R.

The tests take the lesson's shards of 100, 100, 100 and 20 tickets with means 0.4, 0.4, 0.4 and 1.6: weighted 0.475, plain 0.7, 47% too large. Then 4 replicas, and 1 and 3, must end with exactly the weights of one process whose batch is cut in as many parts, and unequal shards must need the weighting.

Afterwards you can say why averaging the averages is wrong, and why the order of additions decides the bits. This is *Data parallelism: averaging gradients*.",
        ),
        milestone(
            "m4_allreduce",
            "All-reduce",
            "Write `all_reduce` in `src/allreduce.rs`, through one rank, by a binomial tree and by a ring, and `Tcp` in `src/tcp.rs`. Through one rank, rank 0 adds everyone's vector in rank order and sends the sum back. The tree reduces to rank 0 in ⌈log₂ P⌉ rounds and broadcasts back. The ring cuts the vector into P chunks, from ⌊c·n/P⌋, and runs P − 1 steps of scatter-reduce and P − 1 of all-gather. `Tcp` joins every pair of ranks by a connection on 127.0.0.1, frames each message with its length, and gives each link a writer thread so that a send never waits. The lab's mesh already showed you connections on 127.0.0.1, the ring's chunks and the tree's rounds; what is new here, and the point of the milestone, is the writer thread a link, the counters, the framing of bytes, the wire's rounding (a group of one sends nothing but still rounds), and a timeout on every socket.

The tests fix every rank's sum to the bit in each algorithm's order and every rank's messages and bytes; the lesson's megabyte, where the ring's busiest rank sends 1.5 MiB at 4 ranks and 1.75 at 8, the tree's root 2 and 3, the one rank 3 and 7; TCP equal to the channels; a ring of 1 MB messages over TCP that must not deadlock; `TCP_NODELAY` and both timeouts on every link; and a partner that stays connected and sends nothing, which must be a timeout and not a hang.

Afterwards you can count what each algorithm sends and say why the ring is chosen for a large gradient. This is *All-reduce and the network under it*.",
        ),
        milestone(
            "m5_ddp",
            "Ranks that train together",
            "Write `Rank` and `train` in `src/ddp.rs`. Each rank is a thread with its replica, its sampler's share and its transport. A step takes its batch from its share, sums its gradient, all-reduces the sum with a plain `all_reduce` in f32, divides by the global count and updates. Every rank ends every step with the same bits. The module's documentation lists the step as it ends up: its loss scale and its skipped steps (`exchange` and `update_scale`) are milestone 7's, and until then the plain all-reduce stands in their place. `train` returns every rank's end, or the error of the lowest rank that failed: never a shorter run.

The tests run 4 ranks through one rank and require exactly milestone 3's one process; 250 tickets on 4 ranks, padded to 63 each, with short batches of 7, against replicas fed the same shares; all algorithms equal at 2 ranks and within rounding at 4; TCP equal to the channels; one gradient a step, on a ring of 4 six messages of 2 338 values; and a rank whose link breaks, which `train` must report.

Afterwards you have DDP's step, written out. This is *Data parallelism: averaging gradients*, on the all-reduce of *All-reduce and the network under it*.",
        ),
        milestone(
            "m6_checkpoint",
            "Checkpoints and an exact resume",
            "Write `encode`, `decode`, `save`, `load` and `train_resumable` in `src/checkpoint.rs`. A checkpoint holds everything the next step needs: the weights, the **momentum**, the epoch and the batch the data stands at, the step, and the loss scale. Its layout is fixed: the magic `GAVG`, a version, the payload's length, the payload, an FNV-1a checksum; 74 880 bytes for this model. A save writes a temporary file, syncs it and renames it over the old one, so a kill leaves the old checkpoint or the new one, never half of one.

The tests check the layout byte by byte, refuse every kind of damage with its own error in a stated order (a length error carries the whole file's length that the header promises, 74 880, not the payload's), read a replaced file through a handle opened before, and stop a run after any of nine steps out of 30, then resume it: it must end with the bits and the losses of the run that was not stopped, on one rank and on three.

Afterwards a killed run costs the steps since the last save and nothing else. This is *Checkpoints, restarts and preemption*.",
        ),
        milestone(
            "m7_precision",
            "Mixed precision and accumulation",
            "Write `exchange` and `update_scale` in `src/precision.rs`, then put them in `Rank::step` in place of milestone 5's plain all-reduce. The exchange multiplies by the loss scale in f32, all-reduces in half precision, and divides by it; if any value is not finite on any rank, every rank skips the step and keeps its weights and momentum. The scale follows GradScaler's rule: halved after an overflow, doubled after so many good steps. Accumulation needs no new code: `take_batches` has taken k micro-batches a step since milestone 1, their gradients go into one running sum, and the sum is divided once by all their tickets; here the tests check what that makes.

The tests send gradients from 10⁻³ down to 2 × 10⁻⁸, which in half precision lose their digits or vanish to zero and come back, within 0.1%, with a scale of 65 536 applied before the conversion; half the bytes; an overflow on one rank skipped by all, and +∞ and −∞ from two ranks that sum to NaN; a scale of 2³⁰ halved three times to 134 217 728; four micro-batches of 8 equal to one batch of 32, bit for bit; one exchange a step; the scaler's state saved and resumed, also from a save with good steps counted; and the program run once with every flag it documents.

Afterwards you can say what the loss scale guards against, and why k micro-batches cost one exchange and not k. This is *Mixed precision and gradient accumulation*.",
        ),
    ]
}

fn milestone(id: &str, title: &str, body: &str) -> Milestone {
    Milestone {
        id: id.to_owned(),
        title: title.to_owned(),
        body: body.to_owned(),
        check: format!("cargo test --test {id}"),
        done_at: String::new(),
    }
}

fn measure(id: &str, label: &str, unit: &str, lower_is_better: bool) -> Measure {
    Measure {
        id: id.to_owned(),
        label: label.to_owned(),
        unit: unit.to_owned(),
        lower_is_better,
        entries: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::*;

    /// The starter crate, found from this crate's own folder.
    fn starter() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(project().path)
    }

    fn reference() -> PathBuf {
        starter().join("../.reference/grad-average")
    }

    fn read(root: &Path, file: &str) -> String {
        std::fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("{file} is missing"))
    }

    /// The library's modules that the starter leaves to write.
    const TO_WRITE: [&str; 8] = [
        "train.rs",
        "shard.rs",
        "average.rs",
        "allreduce.rs",
        "tcp.rs",
        "ddp.rs",
        "checkpoint.rs",
        "precision.rs",
    ];

    /// The files that come written, the same in the starter and the
    /// reference.
    const GIVEN: [&str; 11] = [
        "Cargo.toml",
        "Cargo.lock",
        ".gitignore",
        "src/main.rs",
        "src/model.rs",
        "src/rng.rs",
        "src/half.rs",
        "src/transport.rs",
        "src/config.rs",
        "tests/common/mod.rs",
        "tickets.py",
    ];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "ddp");
        assert_eq!(
            build.title,
            "Data-parallel training, by hand and then with DDP"
        );
        assert!(!build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches('.').count() == 1 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter();
        for file in GIVEN
            .iter()
            .chain(&["README.md", "src/lib.rs", "train_ddp.py"])
        {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        for file in TO_WRITE {
            assert!(
                starter.join("src").join(file).is_file(),
                "the starter has no src/{file}"
            );
        }

        assert_eq!(build.milestones.len(), 7);
        let readme = read(&starter, "README.md");
        let mut ids = BTreeSet::new();
        for (at, milestone) in build.milestones.iter().enumerate() {
            let id = &milestone.id;
            assert!(ids.insert(id), "{id} is there twice");
            assert!(!milestone.title.is_empty(), "{id} has no title");
            assert!(!milestone.body.is_empty(), "{id} says nothing");
            assert!(milestone.done_at.is_empty(), "{id} is ticked");
            let test = milestone
                .check
                .strip_prefix("cargo test --test ")
                .unwrap_or_else(|| panic!("{id}: its check runs no test file"));
            assert!(
                test.starts_with(&format!("m{}_", at + 1)),
                "{id} is out of order"
            );
            assert!(
                starter.join("tests").join(format!("{test}.rs")).is_file(),
                "{id}: the starter has no tests/{test}.rs"
            );
            assert!(
                milestone.body.contains("This is *"),
                "{id} does not say which lesson it applies"
            );
            assert!(
                readme.contains(&format!("`{}`", milestone.check)),
                "the README does not run {id}"
            );
        }
        let test_files = std::fs::read_dir(starter.join("tests"))
            .expect("the starter's tests")
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "rs"))
            .count();
        assert_eq!(test_files, build.milestones.len());
    }

    #[test]
    fn the_measures_are_well_formed() {
        let build = project();
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["tree", "link", "laptop", "cable"]);
        for measure in &build.measures {
            assert!(!measure.label.is_empty());
            assert_eq!(measure.unit, "×");
            assert!(measure.entries.is_empty());
            // The tree's bytes over the ring's, and the link's added time
            // over bytes × delay, are better lower.
            assert_eq!(
                measure.lower_is_better,
                measure.id == "tree" || measure.id == "link"
            );
        }
        // The commands the README runs, for what the labels say.
        let readme = read(&starter(), "README.md");
        for command in [
            "cargo build --release",
            "ga bytes --ranks 2,4,8",
            "ga link --ranks 2 --delay-per-mb 0,8,80",
            "ga train --ranks 4 --transport tcp --steps 200 --checkpoint run --every 50 --stop-after 120",
            "DEV=cpu torchrun --standalone --nnodes=1 --nproc-per-node=2 train_ddp.py",
            "--rdzv-conf=is_host=1 train_ddp.py",
            "uv venv --python 3.14",
            "python3 tickets.py 4096",
            "It needs Rust 1.85 or later",
        ] {
            assert!(
                readme.contains(command),
                "the README does not say {command:?}"
            );
        }
        assert!(build.measures[0].label.contains("9 352 values on 8 ranks"));
        assert!(build.measures[1].label.contains("80 ms a million bytes"));
        assert!(
            build.measures[1]
                .label
                .contains("what the delay adds to a step, over bytes × delay")
        );
        assert!(
            build.measures[1]
                .label
                .contains("global batch of 512 on 2 ranks")
        );
        // The program's defaults are the measures' settings.
        let main = read(&starter(), "src/main.rs");
        for needed in [
            "list(args, \"--ranks\", \"2,4,8\")",
            "flag(args, \"--floats\", PARAMS)",
            "flag(args, \"--batch\", 512)",
            "list(args, \"--delay-per-mb\", \"0,8,80\")",
            "Some(\"link\") => link(&args[1..])",
        ] {
            assert!(main.contains(needed), "main.rs has no {needed:?}");
        }
        // The Python script trains the same model with the same settings.
        let script = read(&reference(), "train_ddp.py");
        for needed in [
            "lr=a.lr, momentum=0.9",
            "\"--lr\", type=float, default=0.05",
            "nn.Linear(64, a.hidden), nn.ReLU(), nn.Linear(a.hidden, 8)",
            "default=128",
            "DistributedSampler(data, num_replicas=world, rank=rank, shuffle=True, seed=0)",
            "sampler.set_epoch(epoch)",
            "Written for PyTorch 2.15.0",
        ] {
            assert!(script.contains(needed), "train_ddp.py has no {needed:?}");
        }
        let skeleton = read(&starter(), "train_ddp.py");
        assert_eq!(skeleton.matches("todo(\"").count(), 5);
        assert!(!skeleton.contains("DDP(model"));
        // The sockets are on the loopback address only.
        assert!(read(&reference(), "src/tcp.rs").contains("TcpListener::bind((\"127.0.0.1\", 0))"));
    }

    /// The starter's every body is still to write, and the reference's
    /// none; their documentation is the same.
    #[test]
    fn the_starter_is_all_todo_and_the_reference_has_none() {
        let (starter, reference) = (starter(), reference());
        let mut todos = 0;
        for file in TO_WRITE {
            let file = format!("src/{file}");
            let (start, done) = (read(&starter, &file), read(&reference, &file));
            todos += start.matches("todo!()").count();
            assert!(
                !done.contains("todo!"),
                "the reference's {file} is not finished"
            );
            for line in start.lines() {
                let line = line.trim();
                if line.starts_with("///") || line.starts_with("//!") {
                    assert!(
                        done.contains(line),
                        "{file}: the reference does not say {line:?}"
                    );
                }
            }
        }
        assert!(todos >= 40, "only {todos} bodies are left to write");
        for root in [&starter, &reference] {
            for file in TO_WRITE.iter().chain(&[
                "lib.rs",
                "model.rs",
                "rng.rs",
                "half.rs",
                "transport.rs",
                "config.rs",
                "main.rs",
            ]) {
                let text = read(root, &format!("src/{file}"));
                assert!(
                    !text.contains("unsafe {") && !text.contains("unsafe fn"),
                    "src/{file} has unsafe code"
                );
            }
            let manifest = read(root, "Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
            assert!(manifest.contains("edition = \"2024\""));
            assert!(manifest.contains("rust-version = \"1.85\""));
            assert!(read(root, "Cargo.lock").matches("[[package]]").count() == 1);
        }
        assert!(read(&starter, "README.md").contains("It needs Rust 1.85 or later"));
        assert!(!read(&reference, "src/lib.rs").contains("#![allow("));
        assert!(read(&starter, "src/lib.rs").contains("#![allow("));
    }

    /// The reference solution runs the starter's own tests, model and
    /// program: its copies of them are the same, byte for byte.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let (starter, reference) = (starter(), reference());
        let mut compared = 0;
        for folder in ["tests", "tests/common"] {
            let names = |root: &Path| -> BTreeSet<String> {
                std::fs::read_dir(root.join(folder))
                    .unwrap_or_else(|_| panic!("{folder} is missing"))
                    .filter_map(Result::ok)
                    .filter(|entry| entry.path().is_file())
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            };
            let files = names(&starter);
            assert_eq!(files, names(&reference), "{folder} holds other files");
            for file in files {
                let path = format!("{folder}/{file}");
                assert!(
                    read(&starter, &path) == read(&reference, &path),
                    "{path} differs between the starter and the reference"
                );
                compared += 1;
            }
        }
        assert_eq!(compared, 8);
        for file in GIVEN {
            assert!(
                read(&starter, file) == read(&reference, file),
                "{file} differs between the starter and the reference"
            );
        }
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let build = project();
        let mut texts = vec![&build.title, &build.about, &build.brief];
        for milestone in &build.milestones {
            texts.extend([&milestone.title, &milestone.body]);
        }
        for measure in &build.measures {
            texts.push(&measure.label);
        }
        for text in texts {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.lines().any(|line| line.starts_with('#')),
                "a heading in: {text}"
            );
            assert!(
                text.matches("```").count().is_multiple_of(2),
                "a code block is left open in: {text}"
            );
        }
        for needed in [
            "learn/builds/grad-average",
            "cargo test --test m1_training",
            "target/release/grad-average bytes --ranks 2,4,8",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "*Where the time goes in a training step*",
            "*Data loading as the usual bottleneck*",
            "*Data parallelism: averaging gradients*",
            "*All-reduce and the network under it*",
            "*DDP, FSDP and DeepSpeed: what each splits*",
            "*Checkpoints, restarts and preemption*",
            "*Mixed precision and gradient accumulation*",
            "*Reading a scaling curve and finding the wall*",
            "*Average gradients by hand, then let DDP do it*",
            "No test runs `train_ddp.py`",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // Timings from the course's server are said to be about, from two
        // shared cores.
        assert!(
            build
                .brief
                .contains("about, on two shared cores (yours will differ)")
        );
        // Every lesson the page names is a lesson of the app.
        let titles: Vec<String> = crate::map::stages()
            .into_iter()
            .flat_map(|s| s.courses)
            .flat_map(|c| (c.lessons)())
            .map(|l| l.title)
            .collect();
        let mut named = Vec::new();
        for text in std::iter::once(&build.brief).chain(build.milestones.iter().map(|m| &m.body)) {
            for (at, piece) in text.split('*').enumerate() {
                if at % 2 == 1
                    && !piece.is_empty()
                    && piece.chars().next().is_some_and(char::is_uppercase)
                {
                    named.push(piece.to_owned());
                }
            }
        }
        assert!(named.len() >= 10, "the page names {} lessons", named.len());
        for name in named {
            assert!(
                titles.iter().any(|t| t == &name),
                "the page names a lesson {name:?} that the app does not have"
            );
        }
    }

    /// The numbers the page quotes are worked out, or are in the tests.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let body = |at: usize| build.milestones[at].body.as_str();
        let test = |name: &str| read(&starter(), &format!("tests/{name}.rs"));

        // The model: 64 → 128 → 8.
        let params = 64 * 128 + 128 + 128 * 8 + 8;
        assert_eq!(params, 9_352);
        assert!(build.brief.contains("**9 352 parameters**"));
        assert!(
            read(&starter(), "src/model.rs").contains("pub const PARAMS: usize = B2 + CLASSES;")
        );
        // The lab's model, 1 024 → 4 096 → 8, is about 450 times larger.
        let lab = 1024 * 4096 + 4096 + 4096 * 8 + 8;
        assert_eq!(lab, 4_231_176);
        assert_eq!(lab / params, 452);
        assert!(build.brief.contains("4.2 million parameters"));
        assert!(build.brief.contains("about 450 times fewer bytes"));
        // --hidden 4096: 299 016 parameters, 1.2 MB, 32 times this model's,
        // 14 times fewer than the lab's.
        let wide = 64 * 4096 + 4096 + 4096 * 8 + 8;
        assert_eq!(wide, 299_016);
        assert_eq!(format!("{:.1}", wide as f64 * 4.0 / 1e6), "1.2");
        assert_eq!((wide as f64 / params as f64).round(), 32.0);
        assert_eq!(lab / wide, 14);
        let readme = read(&starter(), "README.md");
        assert!(readme.contains("`--hidden 4096` makes it 299 016 (1.2 MB a step, 32 times this model's,\nstill 14 times fewer than the lab's)"));
        assert!(readme.contains("uv pip install torch==2.15.0 numpy"));
        for ignored in [".venv/", "run/", "__pycache__/"] {
            assert!(read(&starter(), ".gitignore").lines().any(|l| l == ignored));
        }
        assert!(build.brief.contains("about 600 lines of Rust"));

        // Milestone 2: 10 tickets on 4 ranks, ⌈10/4⌉ = 3 each.
        assert_eq!(10_usize.div_ceil(4) * 4, 12);
        assert!(body(1).contains("10 tickets on 4 ranks, padded to 12"));
        assert!(test("m2_sampler").contains("(s.num_samples(), s.total_size()), (3, 12)"));

        // Milestone 3: (120 + 32) ÷ 320 and (0.4 × 3 + 1.6) ÷ 4.
        assert_eq!(format!("{}", 152.0 / 320.0), "0.475");
        assert_eq!(format!("{:.1}", (0.4 * 3.0 + 1.6) / 4.0), "0.7");
        assert_eq!(format!("{:.0}", 100.0 * (0.7 / 0.475 - 1.0)), "47");
        assert!(body(2).contains("weighted 0.475, plain 0.7, 47% too large"));
        assert!(test("m3_averaging").contains("[152.0_f32 / 320.0]"));

        // Milestone 4: 1 MiB on P ranks.
        let busiest = |p: u64| (2 * (p - 1), p, (p as f64).log2().ceil(), p - 1);
        let (ring4, p4, tree4, one4) = busiest(4);
        let (ring8, p8, tree8, one8) = busiest(8);
        assert_eq!(
            (ring4 as f64 / p4 as f64, ring8 as f64 / p8 as f64),
            (1.5, 1.75)
        );
        assert_eq!((tree4, tree8, one4, one8), (2.0, 3.0, 3, 7));
        assert!(body(3).contains(
            "1.5 MiB at 4 ranks and 1.75 at 8, the tree's root 2 and 3, the one rank 3 and 7"
        ));
        assert!(test("m4_allreduce").contains("(8, 7 * MIB / 4, 3 * MIB, 7 * MIB)"));

        // Milestone 5: 250 on 4 ranks; chunks of 9 352 on a ring of 4.
        assert_eq!(250_usize.div_ceil(4), 63);
        assert_eq!(63 % 8, 7);
        assert_eq!(9_352 / 4, 2_338);
        assert!(
            body(4).contains("250 tickets on 4 ranks, padded to 63 each, with short batches of 7")
        );
        assert!(body(4).contains("six messages of 2 338 values"));
        assert!(test("m5_ddp").contains("6 * 2_338 * 4 * steps as u64"));

        // Milestone 6: 16 + 40 + 8 × 9 352 + 8 bytes.
        assert_eq!(16 + 40 + 8 * 9_352 + 8, 74_880);
        assert!(body(5).contains("74 880 bytes for this model"));
        assert!(test("m6_checkpoint").contains("for stop in [1, 3, 4, 5, 12, 13, 14, 26, 29]"));
        assert!(body(5).contains("any of nine steps out of 30"));

        // Milestone 7: 2³⁰ halved three times; 2¹⁶; 4 × 8 = 32.
        assert_eq!((1_u64 << 30) >> 3, 134_217_728);
        assert!(body(6).contains("2³⁰ halved three times to 134 217 728"));
        assert!(test("m7_precision").contains("(134_217_728.0, 3, 3)"));
        assert_eq!(1 << 16, 65_536);
        assert!(test("m7_precision").contains("let s = 65_536.0_f32;"));
        assert!(test("m7_precision").contains("vec![1e-3, 1e-5, 1e-7, 2e-8]"));
        assert!(body(6).contains("four micro-batches of 8 equal to one batch of 32"));

        // What the course's server printed, and what the text makes of it.
        let n = 9_352 * 4;
        assert_eq!(n, 37_408);
        assert_eq!(
            (3 * n, 14 * (9_352 / 8) * 4, 7 * n),
            (112_224, 65_464, 261_856)
        );
        assert_eq!(2 * 7 * n, 523_712);
        assert_eq!(format!("{:.2}", 112_224.0 / 65_464.0), "1.71");
        assert!(
            build
                .brief
                .contains("    8  tree                  112224      112224")
        );
        assert!(
            build
                .brief
                .contains("    8  ring                   65464       65464")
        );
        assert!(
            build
                .brief
                .contains("the tree's busiest rank sends 1.71 times as much")
        );
        // The link: bytes × delay, the break-even delay and the speed-ups
        // of the quoted run (the program divides unrounded times, so only
        // where the rounded ones agree); the ranges of the ten runs.
        assert_eq!(format!("{:.3}", 8.0 * 37_408.0 / 1e6), "0.299");
        assert_eq!(format!("{:.3}", 80.0 * 37_408.0 / 1e6), "2.993");
        assert_eq!(format!("{:.1}", (3.71 - 1.65) / 0.037_408), "55.1");
        assert_eq!(format!("{:.2}", 3.71 / 3.95), "0.94");
        assert_eq!(format!("{:.2}", 7.07 - 3.95), "3.12");
        // The step at 80 minus the step at 0, of every run, over 2.993 ms.
        // In hundredths of a millisecond, as printed.
        let added = [314, 377, 323, 419, 346, 312, 315, 330, 435, 299];
        let ratio = |a: u32| f64::from(a) / 100.0 / (80.0 * 37_408.0 / 1e6);
        let (low, high) = (*added.iter().min().unwrap(), *added.iter().max().unwrap());
        assert_eq!((low, high), (299, 435));
        assert_eq!(
            format!("{:.2} to {:.2}", ratio(low), ratio(high)),
            "1.00 to 1.45"
        );
        let readme = read(&starter(), "README.md");
        assert!(readme.contains("the tree's busiest rank sends 1.71 times as much"));
        for text in [&build.brief, &readme] {
            for needed in [
                "rank 0 sent 37408 bytes a step, bytes x delay 2.993 ms",
                "+3.12 ms against delay 0; speed-up over 1 rank 0.53",
                "= 55.1 ms a million bytes",
                "The step at 80 was 2.99 to 4.35 ms longer than at 0",
                "That ratio, 1.00 to 1.45 here, is the measure.",
                "0.84 to 1.29 with no delay, 0.52 to 1.13 at 8, 0.45 to 0.60 at 80",
                "may be slower than one rank at any delay",
            ] {
                assert!(
                    text.contains(needed),
                    "the link's text leaves out {needed:?}"
                );
            }
        }
        assert!(
            readme.contains("rank 0: weights be7a9ced029f06ab, sent 600 messages, 5611200 bytes")
        );

        // The limits the brief states.
        let common = read(&starter(), "tests/common/mod.rs");
        assert!(common.contains("LIMIT: Duration = Duration::from_secs(30)"));
        assert!(build.brief.contains("after 30 seconds"));
        assert!(
            read(&starter(), "src/transport.rs")
                .contains("LINK_LIMIT: Duration = Duration::from_secs(10)")
        );
        assert!(build.brief.contains("at most 10 seconds for a message"));
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("ddp").expect("the build is ready");
        assert_eq!(build.course, "training");
        assert_eq!(build.course_title, "Distributed training");
        assert_eq!(build.path, "learn/builds/grad-average");
        assert!(starter().join("src/main.rs").is_file());
    }
}
