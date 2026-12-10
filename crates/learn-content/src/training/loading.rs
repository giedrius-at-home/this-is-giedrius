//! Lesson 2: data loading as the usual bottleneck.
//!
//! Its figures: worker processes that build batches and a GPU that takes
//! them in order, simulated step by step with PyTorch's queues
//! (`num_workers`, `prefetch_factor`, round-robin indices, in-order
//! delivery) on a laptop's cores; an epoch read from object storage or a
//! local disk as files or shards, by a model of requests and a link; a
//! stream sorted by class through a shuffle buffer, read as one file or as
//! shards; and `DistributedSampler`'s padding and striding, with and
//! without `set_epoch`.
//!
//! Sources, all read on 10 December 2026: PyTorch 2.15.0, the page
//! `torch.utils.data` (whose source links point at tag v2.15.0), the
//! source of `torch/utils/data/dataloader.py` and
//! `torch/utils/data/distributed.py` at tag v2.15.0, and the notes
//! "Reproducibility" and "CUDA semantics"; pyarrow 26.0.1 (run here); the
//! LUMI documentation's pages "Storage" and on SquashFS images; NVIDIA's
//! DALI user guide (no version on the page; Git SHA 3c14d03).

use std::sync::OnceLock;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![loading()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "dl-workers" => Box::new(Workers::new(spec)),
        "dl-storage" => Box::new(Storage::new(spec)),
        "dl-shuffle" => Box::new(Shuffle::new(spec)),
        "dl-sampler" => Box::new(Sampler::new(spec)),
        _ => return None,
    })
}

/// The loader of `loading.rs`, built with rustc 1.99.1 `-O` and run on the
/// server: the part that matters.
const PROGRAM: &str = r#"const BATCH: usize = 64;
const ROUNDS: u32 = 20_000;

fn decode(seed: u64) -> u64 { // a fixed amount of integer work a sample
    let mut h = seed;
    for _ in 0..ROUNDS {
        h ^= h >> 33;
        h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    }
    h
}

fn make_batch(first: u64) -> Vec<u64> {
    (0..BATCH as u64).map(|i| decode(first + i)).collect()
}

// workers threads, each building every workers-th batch, a channel that
// holds workers × prefetch batches, and a consumer that sleeps `model` a batch
let (tx, rx) = sync_channel::<Vec<u64>>(workers * prefetch);
for w in 0..workers {
    let tx = tx.clone();
    handles.push(thread::spawn(move || {
        let mut b = w;
        while b < batches {
            if tx.send(make_batch((b * BATCH) as u64)).is_err() { return; }
            b += workers;
        }
    }));
}
drop(tx);
for batch in rx.iter() {
    sink ^= batch[0];
    thread::sleep(model);
}"#;

/// What it printed.
const RUN: &str = "decode: about 69 us of CPU a sample, one thread
model: 1.46 ms a batch of 64, a ceiling of 43714 samples/s
workers 0, prefetch 2: 11565 samples/s
workers 1, prefetch 2: 17826 samples/s
workers 2, prefetch 2: 26901 samples/s
workers 3, prefetch 2: 28336 samples/s
workers 4, prefetch 2: 27973 samples/s";

/// What it printed for small files against one file.
const FILES_RUN: &str =
    "1000 files of 4 KiB: 4.31 ms; one file of 4000 KiB: 0.30 ms (best of 5, page cache)";

/// What it printed for a shuffle buffer over a sorted stream.
const SHUFFLE_RUN: &str = "buffer    1: mean move     0.0, most places earlier    0, classes a batch 1.00, mixed batches 0 of 64
buffer   16: mean move    11.3, most places earlier   15, classes a batch 1.22, mixed batches 0 of 64
buffer   64: mean move    46.3, most places earlier   63, classes a batch 1.48, mixed batches 0 of 64
buffer  256: mean move   181.3, most places earlier  255, classes a batch 2.94, mixed batches 0 of 64
buffer 1024: mean move   653.7, most places earlier 1023, classes a batch 5.88, mixed batches 0 of 64
buffer 4096: mean move  1379.3, most places earlier 3998, classes a batch 8.00, mixed batches 63 of 64";

/// The pyarrow script, run here with pyarrow 26.0.1.
const PARQUET: &str = r#"import sys
import pyarrow as pa
import pyarrow.parquet as pq

path = sys.argv[1] + "/tickets.parquet"
n = 50_000
words = ["invoice", "login", "parcel", "refund", "password", "late", "charged", "twice"]
reason = [" ".join(words[(i * 7 + j) % 8] for j in range(6)) for i in range(n)]
label = [i % 8 for i in range(n)]
pq.write_table(pa.table({"reason": reason, "label": label}), path, row_group_size=10_000)

f = pq.ParquetFile(path)
print(pa.__version__, f.metadata.num_rows, "rows in", f.num_row_groups, "row groups")
rg = f.read_row_group(0, columns=["reason", "label"])
print(rg.num_rows, rg.column("label").slice(0, 5).to_pylist())


def row_groups_of(worker_id, num_workers, count):
    return [g for g in range(count) if g % num_workers == worker_id]


for w in range(2):
    print("worker", w, "reads row groups", row_groups_of(w, 2, f.num_row_groups))"#;

/// What it printed.
const PARQUET_RUN: &str = "26.0.1 50000 rows in 5 row groups
10000 [0, 1, 2, 3, 4]
worker 0 reads row groups [0, 2, 4]
worker 1 reads row groups [1, 3]";

/// The script for laptopone and the CPU machines: PyTorch 2.15.0, NOT RUN.
const SCRIPT: &str = r#"import time
import torch
from torch.utils.data import DataLoader, Dataset


class Tickets(Dataset):
    """Stands for reading and tokenising a ticket: plain Python work."""

    def __init__(self, n=5_000, cost=20_000):
        self.n, self.cost = n, cost

    def __len__(self):
        return self.n

    def __getitem__(self, i):
        h = i
        for _ in range(self.cost):  # the CPU cost of one ticket
            h = (h * 1103515245 + 12345) & 0x7FFFFFFF
        return torch.full((128,), h % 30_000, dtype=torch.int64), i % 8


def rate(workers, prefetch, dev):
    loader = DataLoader(
        Tickets(), batch_size=256, shuffle=True, num_workers=workers,
        prefetch_factor=prefetch if workers > 0 else None,
        pin_memory=dev == "cuda", persistent_workers=workers > 0,
    )
    for epoch in range(2):
        t, n = time.perf_counter(), 0
        for x, y in loader:
            x = x.to(dev, non_blocking=True)
            n += len(y)
        if dev == "cuda":
            torch.cuda.synchronize()
        s = time.perf_counter() - t
        print(f"workers {workers} prefetch {prefetch} epoch {epoch}: {n / s:.0f} samples/s")


if __name__ == "__main__":
    dev = "cuda" if torch.cuda.is_available() else "cpu"
    one = Tickets(n=1000)
    t = time.perf_counter()
    for i in range(1000):
        one[i]
    print(f"one ticket: {time.perf_counter() - t:.3f} ms")  # 1000 tickets: s = ms each
    for workers in (0, 1, 2, 4, 6, 8, 12):
        rate(workers, 2, dev)
    rate(6, 1, dev)
    rate(6, 4, dev)"#;

/// The running example: tickets, the batch, the model's rate (from the
/// last lesson: 80 ms a step at batch 256) and the CPU cost of a ticket.
const TICKETS: u64 = 3_000_000;
const BATCH: u64 = 256;
const MODEL_RATE: f64 = 3200.0;
const TICKET_MS: f64 = 2.0;
/// The memory question: images of 3 × 224 × 224 in 32-bit floats.
const IMAGE_BYTES: f64 = 3.0 * 224.0 * 224.0 * 4.0;
const IMG_WORKERS: f64 = 8.0;
const IMG_PREFETCH: f64 = 2.0;
/// The displacement question: a shuffle buffer of this many tickets.
const BUFFER_Q: u64 = 10_000;

#[allow(clippy::too_many_lines)]
fn loading() -> Lesson {
    let workers_needed = (MODEL_RATE * TICKET_MS / 1000.0).ceil();
    let one_worker = 1000.0 / TICKET_MS;
    let sims = sims();
    let (fed, short, p1) = (&sims.fed, &sims.short, &sims.p1);
    let at3 = &sims.at3;
    let slow = |w: f64| at3.curve[w as usize].thr;
    let wall_w = at3.wall_at();
    let ceiling3 = f64::from(FREE_CORES) / (3.0 * BATCH as f64 / 1000.0) * BATCH as f64;
    let batch_img = BATCH as f64 * IMAGE_BYTES;
    let inflight = IMG_WORKERS * IMG_PREFETCH * batch_img;
    let shards = Storage::new(&fig("dl-storage").set("conns", 2).set("shard", 3));
    let open_goal = Shuffle::shards(OPEN_GOAL_STOP).unwrap_or(1);
    let at_goal = Shuffle::mix(Some(open_goal), 1);
    let at_half = Shuffle::mix(Some(open_goal / 2), 1);
    let at_goal_buf = Shuffle::mix(Some(open_goal), 64);
    Lesson::new("training", "loading", "Data loading as the usual bottleneck", 25)
    .summary("Size a PyTorch DataLoader from the model's rate and the CPU cost of a sample, follow an index to a worker and a batch back, count the batches and bytes in flight, choose shards over small files on object storage and on a cluster, say what a shuffle buffer does and does not mix, and give every rank its own share with DistributedSampler.")
    .text(&format!(
        r#"
*Where the time goes in a training step* ended with the loader in its own thread, feeding a queue, and the loop running near the slower of two ceilings. This lesson is about the loader's ceiling: what sets it, how PyTorch raises it, and why it is so often the lower one.

Loading is slow for two reasons, and neither is the GPU's. It is **CPU work**: bytes must be decoded (Parquet pages decompressed, text split into words and mapped to token ids, JPEGs turned into pixels), augmented and collated, and in a PyTorch job much of that runs as Python. And it is **I/O**: every sample must come from somewhere, a local disk, a network file system or object storage, and each of those charges for a request as well as for its bytes.

The running example: the help desk's classifier trains on {} tickets in batches of {BATCH}, and the last lesson's step of 80 ms gives the model a ceiling of {} tickets a second. Say that reading and tokenising one ticket takes {} ms of one core (the example's choice: some tens of thousands of Python operations). One core then supplies {} tickets a second, a sixth of what the model eats. The rest of the lesson is how to close that gap, and what it costs in cores, memory and storage requests.
"#,
        grouped(u128::from(TICKETS)),
        grouped(MODEL_RATE as u128),
        tidy(TICKET_MS, 1),
        grouped(one_worker as u128),
    ))
    .text(
        r#"
**The DataLoader, from PyTorch 2.15.0.** Everything below is from the page `torch.utils.data` and the source of `torch/utils/data/dataloader.py` at tag v2.15.0. A loader is put together from four parts:

- a **dataset**. A **map-style** dataset has `__getitem__(i)` and `__len__()`: any sample by its index, which is what a folder of files or a table with an index gives. An **iterable-style** dataset (`IterableDataset`) has only `__iter__()`: a stream, which is what a sequence of shards or a database cursor gives.
- a **sampler**, which yields the indices of a map-style dataset in the order of an epoch: `shuffle=True` makes a `RandomSampler` (and its `generator` argument is, in the page's words, the RNG "used by RandomSampler to generate random indexes").
- a **batch sampler**, which groups the indices into lists of `batch_size`; `drop_last=True` is "to drop the last incomplete batch, if the dataset size is not divisible by the batch size".
- a **`collate_fn`**, which turns a list of samples into a batch; the default stacks tensors and "always prepends a new dimension as the batch dimension".

```python
loader = DataLoader(tickets, batch_size=256, shuffle=True, num_workers=7,
                    prefetch_factor=2, pin_memory=True, persistent_workers=True)
for x, y in loader:
    x, y = x.to("cuda", non_blocking=True), y.to("cuda", non_blocking=True)
```

With `num_workers=0`, the default, "data fetching is done in the same process a DataLoader is initialized": the loop of the last lesson that took turns. With `num_workers` above 0, PyTorch starts that many **worker processes**, and the page says why processes: "Within a Python process, the Global Interpreter Lock (GIL) prevents true fully parallelizing Python code across threads." The page says nothing about free-threaded Python builds, so neither does this lesson.
"#,
    )
    .choice(
        "gil",
        "Your `Dataset.__getitem__` tokenises a ticket in plain Python. Why does PyTorch 2.15.0 run `num_workers` loaders as processes and not as threads of your training process?",
        &[
            "Threads cannot share the dataset object, processes can",
            "In one Python process of the standard build the GIL lets only one thread run Python at a time, so threads would not tokenise in parallel",
            "Each worker needs its own CUDA context to copy batches to the GPU",
            "Starting a process is cheaper than starting a thread",
        ],
        1,
        "The documentation's reason: within a process, the GIL prevents parallel Python across threads. Tokenising in Python holds the GIL, so eight threads would take turns on one core's worth of interpreter. Separate processes each have their own interpreter and GIL.
\nThe price is the opposite of the first option: threads share memory for free, while processes must be given a copy of the dataset and must send batches back through queues. Workers do not touch the GPU at all (they build CPU tensors; the main process copies them), and a process costs more to start than a thread, which is why `persistent_workers` exists.",
    )
    .text(&format!(
        r#"
**How an index travels to a worker, and a batch comes back.** In `dataloader.py` at v2.15.0, when you start iterating, the main process makes one `multiprocessing_context.Queue()` of indices per worker and one `_worker_result_queue` for all of them, and starts each worker as `multiprocessing_context.Process(target=_utils.worker._worker_loop, ...)` with `w.daemon = True`. Then it primes the pipe: `for _ in range(self._prefetch_factor * self._num_workers):` it sends a batch's indices to the next worker in turn, `worker_queue_idx = next(self._worker_queue_idx_cycle)` and `self._index_queues[worker_queue_idx].put((self._send_idx, index))`. A worker takes a list of indices, calls `__getitem__` for each, collates, and puts the batch on the result queue; tensors travel through shared memory, the rest is pickled. With `pin_memory=True` a thread in the main process (`_utils.pin_memory._pin_memory_loop`) moves each batch into page-locked memory on its way to you. Each batch you take lets the main process send one more list of indices: `_process_data` calls `_try_put_index()` once for each batch returned, so the count stays at `max_tasks = self._prefetch_factor * self._num_workers` (exceeding it would be a bug: the method asserts it).

So the numbers to know:

- **`prefetch_factor`**: "Number of batches loaded in advance by each worker." The source sets it to 2 when it is `None` and `num_workers > 0`, and refuses a value with `num_workers == 0` ("prefetch_factor option could only be specified in multiprocessing"). At most workers × prefetch factor batches are in flight.
- **`in_order=True`** (the default): batches come out in the sampler's order. If the next one in order is slow, faster ones wait behind it; `in_order=False` lets "the data loader ... not enforce that batches are returned in a first-in, first-out order".
- **`persistent_workers=False`** (the default): workers are started for each epoch's iterator and shut down at its end. With `True`, "the data loader will not shut down the worker processes after a dataset has been consumed once", which saves their start-up every epoch.
- Too many: the source's `check_worker_number_rationality` warns "This DataLoader will create ... worker processes in total" when you ask for more than it finds cores for.

The arithmetic of the example: workers needed = the model's rate × CPU seconds a sample = {} × {} s = {}.
"#,
        grouped(MODEL_RATE as u128),
        tidy(TICKET_MS / 1000.0, 3),
        tidy(MODEL_RATE * TICKET_MS / 1000.0, 1),
    ))
    .number(
        "workers",
        &format!(
            "The model takes {} tickets a second, and one ticket costs a worker {} ms of CPU. What is the fewest whole workers whose total rate reaches the model's, if each has a core of its own?",
            grouped(MODEL_RATE as u128),
            tidy(TICKET_MS, 1),
        ),
        workers_needed,
        "workers",
        &format!(
            "Each worker supplies 1 ÷ {} s = {} tickets a second, so {} ÷ {} = {}, rounded up to {}. Six would supply {}, short by {} a second, and the GPU would wait about {} of the time.
\nThe same sum in core-seconds: the model eats {} tickets a second, each needs {} s of CPU, so the loader needs {} cores' worth of work every second. Whether {} workers are enough on a real machine depends on whether {} cores are free for them, which the next figure models.",
            tidy(TICKET_MS / 1000.0, 3),
            grouped(one_worker as u128),
            grouped(MODEL_RATE as u128),
            grouped(one_worker as u128),
            tidy(MODEL_RATE / one_worker, 1),
            workers_needed,
            grouped((6.0 * one_worker) as u128),
            grouped((MODEL_RATE - 6.0 * one_worker) as u128),
            pct(1.0 - 6.0 * one_worker / MODEL_RATE),
            grouped(MODEL_RATE as u128),
            tidy(TICKET_MS / 1000.0, 3),
            tidy(MODEL_RATE * TICKET_MS / 1000.0, 1),
            workers_needed,
            workers_needed,
        ),
    )
    .hint("One worker makes 1 ÷ 0.002 tickets a second. How many of those make 3 200?")
    .text(&format!(
        r#"
**A loader in miniature, run on this server.** No PyTorch here, so the same structure in Rust: worker threads (in Rust threads run in parallel; there is no GIL) that each build every W-th batch of 64 samples, a "decode" of a fixed amount of integer work a sample, and a bounded channel of workers × 2 batches to a consumer that sleeps a fixed time a batch, standing for a model whose ceiling is three times one worker's rate:

```rust
{PROGRAM}
```

Built with `rustc -O` (1.99.1) and run with workers from 0 (the consumer decodes for itself, in turns) to 4. The numbers are about, on two shared cores:

```
{RUN}
```

Zero workers ran in turns, below both ceilings, as the last lesson's loop did. One worker overlapped the decoding with the "model" and ran at about its own rate (about 17 800 a second, faster than the 69 µs measured cold at the start). Two workers gave about 26 900. Three and four gave about the same as two, 28 300 and 28 000: this server has two cores, and a third worker only shares them. The curve stops at 2 here; on laptopone it would go on to about its free cores, and no further.
"#
    ))
    .figure(
        fig("dl-workers"),
        &format!(
            "A model of a DataLoader on laptopone, simulated millisecond by millisecond for {} s and measured over the last {} s. Workers build whole batches of {BATCH} tickets at the CPU cost you set, each batch's cost varying between half and one and a half times it (tickets differ in length); they share {FREE_CORES} cores (8, less one for the main process: the model's choice, ignoring SMT), so beyond {FREE_CORES} each runs slower. Indices go to the workers in turn, at most workers × prefetch factor batches are outstanding, and the GPU takes batches in order at the model's rate. The bars are the throughput for 0 to 16 workers at the same settings.",
            SIM_END / 1000,
            (SIM_END - SIM_FROM) / 1000,
        ),
    )
    .goal(
        "fewest",
        &format!(
            "At {} ms a ticket and the model's {} a second, find the fewest workers that keep the GPU waiting less than 2% of the time.",
            tidy(TICKET_MS, 1),
            grouped(MODEL_RATE as u128),
        ),
        fig("dl-workers"),
        "cost=2&rate=3200&prefetch=2&fewest=1",
        &format!(
            "{} workers, as the sum said. With {} the GPU waits {} of the time; with {} it waits {}, and the finished batches waiting for the GPU average {} (the queue is full, which is what being fed looks like).
\nNow set the prefetch factor to 1 at {} workers: the GPU waits {}. With one batch outstanding per worker, a worker that finishes must wait until its batch has been taken before it is sent new indices, and a slow batch holds up the faster ones behind it, because they come out in order. The default of 2 is there to cover exactly that.",
            workers_needed,
            workers_needed - 1.0,
            pct(short.current().idle),
            workers_needed,
            pct(fed.current().idle),
            tidy(fed.current().wait_mean, 1),
            workers_needed,
            pct(p1.current().idle),
        ),
    )
    .hint("Add workers one at a time and watch the GPU's waiting share fall under 2%.")
    .goal(
        "wall",
        "Now make a ticket cost 3 ms. The 7 free cores of laptopone can then supply at most 7 ÷ (0.003 s × 256) batches a second. Find the fewest workers that bring the throughput within 3% of that.",
        fig("dl-workers"),
        "cost=3&rate=3200&prefetch=2&wall=1",
        &format!(
            "{wall_w} workers, at {} tickets a second. The sum asks for {} × 0.003 = {} workers, but only {FREE_CORES} cores are free, so the cores cap the loader at {FREE_CORES} ÷ (0.003 s × {BATCH}) = {} batches a second, {} tickets, and the GPU waits about {} whatever you do (the batches in the measured stretch vary in cost, so a bar can pass this cap by a few percent). {FREE_CORES} workers give {}, not the full {}: a worker that has finished a batch sometimes waits for its next indices, and its core idles. One or two more workers fill those moments; beyond that the bars stay level, give or take the model's noise.
\nPast that, workers only share the cores, and each one holds another two batches in memory. The ways out cut the CPU seconds a sample: tokenise once and store the token ids, decode on the GPU, or move the work to the job that writes the data.",
            grouped(slow(f64::from(wall_w)).round() as u128),
            grouped(MODEL_RATE as u128),
            tidy(MODEL_RATE * 0.003, 1),
            tidy(ceiling3 / BATCH as f64, 2),
            grouped(ceiling3.round() as u128),
            pct(1.0 - ceiling3 / MODEL_RATE),
            grouped(slow(f64::from(FREE_CORES)).round() as u128),
            grouped(ceiling3.round() as u128),
        ),
    )
    .hint("7 ÷ 0.768 s is about 9.1 batches, 2 333 tickets a second. Find the first bar within 3% of that.")
    .text(&format!(
        r#"
**What the queue holds, and where.** Every batch in flight is memory in the host's RAM: at most workers × prefetch factor batches being built or waiting (the count includes those on their way through the pin-memory thread), plus the one your loop holds; while a batch is pinned it briefly exists twice. For the tickets that is little: {BATCH} tickets of 512 token ids in 64-bit integers is {} a batch. For images it is not: {BATCH} images of 3 × 224 × 224 in 32-bit floats are {} a batch.

**Pinned memory.** PyTorch 2.15.0's note "CUDA semantics": "Host to GPU copies are much faster when they originate from pinned (page-locked) memory", "once you pin a tensor or storage, you can use asynchronous GPU copies. Just pass an additional non_blocking=True argument to a to() or a cuda() call. This can be used to overlap data transfers with computation", and "You can make the DataLoader return batches placed in pinned memory by passing pin_memory=True to its constructor". It also warns: "If you overuse pinned memory, it can cause serious problems when running low on RAM". The GPU course shows the hardware behind it.

**What fork copies.** On Linux the default start method is, from the page, "forkserver() for Python >= 3.14; fork() for Python < 3.14"; "On Windows and MacOS, spawn() is the default". With `fork`, a worker starts as a copy of the main process, and *Virtual memory and the page cache* showed that the copy shares every page until one side writes it (copy-on-write). The page's warning: "After several iterations, the loader worker processes will consume the same amount of CPU memory as the parent process" for Python objects they read. Reading a Python object writes its reference count, and that write copies the page; a dataset kept as a list of a million Python strings is copied into every worker, page by page. The page's cure is to keep the data in "non-refcounted representations such as Pandas, Numpy or PyArrow objects": one buffer, no counts to write. That story needs `fork`, which you now have to ask for (`multiprocessing_context="fork"`). With `forkserver` (Linux from Python 3.14, which Ubuntu 26.04 ships, so the laptops) and with `spawn` (the Mac) there is no copy-on-write: the dataset object is pickled into each worker when it starts, so a list of a million strings, and a NumPy or Arrow buffer too, is copied whole into every worker. There the cure is to give the dataset only a path and open (or memory-map) the file in each worker, so that the page cache shares the pages. With both, the script's code must sit under `if __name__ == "__main__":`, and the dataset class must be importable.

**Doing less work a sample.** When the cores run out, cut the cost a sample. Tokenise once, store the token ids (a 16-bit unsigned column, two bytes a token in memory for a vocabulary of at most 65 536; Parquet stores it as INT32 marked as 16-bit, and its encodings and compression make it small on disk) and read those: a cache of decoded data trades storage for CPU, and for images it can trade a lot (decoded pixels are many times their JPEG). Or decode on the GPU: NVIDIA's DALI "is a GPU-accelerated library for data loading and pre-processing" and "can be used as a portable drop-in replacement for built in data loaders and data iterators".
"#,
        bytes(BATCH as f64 * 512.0 * 8.0),
        bytes(batch_img),
    ))
    .about(
        "inflight",
        &format!(
            "An image model's loader has {} workers with the default prefetch factor, and a batch is {BATCH} images of 3 × 224 × 224 in 32-bit floats. At most how many GiB of batches are in flight in the workers and queues?",
            IMG_WORKERS,
        ),
        (inflight / GIB * 100.0).round() / 100.0,
        0.02,
        "GiB",
        &format!(
            "A batch: {BATCH} × 3 × 224 × 224 × 4 bytes = {} bytes, {}. In flight: {} workers × 2 = {} batches, {} bytes, {}.
\nAdd the batch your loop holds, and with `pin_memory=True` the second copy of the one being pinned. The tempting answers are {} (one batch per worker: the prefetch factor forgotten) and twice the right one (a prefetch factor of 2 counted as 2 beyond the batch being built). Raising the prefetch factor to 4 here doubles it; if the GPU already waits less than a few percent, it buys nothing but memory.",
            grouped(batch_img as u128),
            bytes(batch_img),
            IMG_WORKERS,
            IMG_WORKERS * IMG_PREFETCH,
            grouped(inflight as u128),
            bytes(inflight),
            bytes(IMG_WORKERS * batch_img),
        ),
    )
    .hint("Batches in flight = workers × prefetch factor; multiply by one batch's bytes and divide by 2³⁰.")
    .text(&format!(
        r#"
**Random access against sequential reads.** A map-style dataset of one file a ticket reads in the sampler's order: random, one request a sample. *Files on object storage: ranges, sizes and small files* showed what a request costs there: a wait for the first byte (50 ms in its examples) before any bytes come. A small file is nearly all wait. Even with everything in the page cache, opening many files costs more than reading one; the same program on this server:

```
{FILES_RUN}
```

The same 4 000 KiB, about 14 times slower as files, and that is the best case: from the cache, with no request crossing a network. Two cautions about such numbers. The files were just written, so they came from the page cache (*Virtual memory and the page cache*), and so will the second epoch of any data set that fits in RAM: an epoch timed twice is fast the second time, and a loader benchmark that runs only warm measures the cache, not the storage. Time the first epoch, or a data set larger than the RAM, for the cold case.
"#
    ))
    .choice(
        "pagecache",
        "On laptopthree (31 GB of RAM) you time a loader over a 12 GB folder of ticket files: the first epoch takes 9 minutes, the second 1 minute. What does the second number tell you about training on the cluster, where the data sits on a shared file system?",
        &[
            "Little: the second epoch came from the page cache, which a larger data set or a fresh node will not have",
            "The loader warms up, so on the cluster too every epoch after the first takes about 1 minute",
            "The first epoch was slowed by Python's imports and worker start-up",
            "The disk is about 9 times faster than reading over the network",
        ],
        0,
        "12 GB fits in 31 GB of RAM, so the kernel kept the files' pages after the first read and the second epoch read memory. On the cluster the data set may not fit the node's memory, the node may be new, and other jobs evict pages: plan for the first number.
\nStart-up of workers costs seconds, not eight minutes. Nothing here compares the disk with a network; both epochs read the same disk, or none.",
    )
    .figure(
        fig("dl-storage").set("conns", 4),
        &format!(
            "An epoch of the help desk's {} tickets of 4 KiB, read as one request a file or a shard of many tickets. A model with the round numbers of *Files on object storage*: object storage answers a request after 50 ms, then sends 100 MiB/s a connection, and the node's link carries 1 000 MiB/s in all; a local SSD answers after 0.1 ms and reads 1 000 MiB/s a request, 2 000 MiB/s in all. Requests run on the connections you set, one after another on each. The epoch takes the longer of the requests' time and the link's time.",
            grouped(u128::from(TICKETS)),
        ),
    )
    .goal(
        "smallest",
        "On object storage with 16 connections, find the smallest shard at which the epoch is bound by the link and not by the requests.",
        fig("dl-storage").set("conns", 4),
        "store=0&conns=16&smallest=1",
        &format!(
            "Shards of 10 000 tickets, 300 requests. With 16 connections the link's time is {} in every case: {} at 1 000 MiB/s. One ticket a file makes {} requests: {} × 50 ms ÷ 16 = {}. Shards of 1 000 are {} requests of {} at {} each, {}: still over the link. Shards of 10 000 are 300 requests of {} at {} each, {}, under it.
\nFrom there a bigger shard buys nothing; only a faster link or less data does. With 4 connections the same shards are still bound by requests ({}): connections and shard size trade against each other, and shards of tens to hundreds of megabytes are what makes the trade easy.",
            secs(Storage::at(0, 16, 3).link),
            bytes(TICKETS as f64 * SAMPLE_BYTES),
            grouped(u128::from(TICKETS)),
            grouped(u128::from(TICKETS)),
            secs(Storage::at(0, 16, 0).requests),
            grouped(u128::from(TICKETS / 1000)),
            bytes(1000.0 * SAMPLE_BYTES),
            ms_text(Storage::request_ms(0, 2)),
            secs(Storage::at(0, 16, 2).requests),
            bytes(10_000.0 * SAMPLE_BYTES),
            ms_text(Storage::request_ms(0, 3)),
            secs(Storage::at(0, 16, 3).requests),
            secs(shards.epoch().requests),
        ),
    )
    .hint("Keep 16 connections and step the shard size up until the epoch line says the link.")
    .text(&format!(
        r#"
**Shards, read in order.** The cure is to store many samples a file and read each file from start to end: WebDataset's tar files of samples, TFRecord files, or Parquet files whose row groups (*Parquet from the footer up*) are the natural unit for a worker. A loader over shards is an `IterableDataset`, and the page warns what happens with workers: "each worker process will have a different copy of the dataset object", so "naive multi-process loading will often result in duplicated data". The fix is to split the shards among workers with `torch.utils.data.get_worker_info()`, which "when called in a worker process, returns information about the worker" (its `id` and `num_workers`). The split itself, with pyarrow 26.0.1 on this server, over a file of 50 000 tickets in row groups of 10 000:

```python
{PARQUET}
```

```
{PARQUET_RUN}
```

Inside `__iter__`, `info = get_worker_info()` gives `info.id` and `info.num_workers` for `worker_id` and `num_workers` (and `None` in the main process). Each worker then reads whole row groups in order. Where the data is written by Spark, as on Databricks, the writing job is where the shards are made: a few hundred megabytes a file, row groups of a few thousand rows, and the samples already in a random order if the job can afford a shuffle once. Petastorm, a data access library from Uber, reads Parquet for training in this way.

**On a cluster, the same problem has a metadata server.** A parallel file system such as Lustre keeps file names and sizes on metadata servers apart from the data. LUMI's storage page: "A lot of small files negatively impact all users by stressing the file system metadata servers"; its quotas allow 100 000 files in a project directory and 2 000 000 in project scratch, so {} ticket files do not even fit. Its advice for data sets of many small files is to pack them into one SquashFS image, which "reduces the load on parallel filesystems like Lustre by packaging numerous small files into a single, compressed file", made with `mksquashfs data data.sqsh -processors 4` and mounted into a container with `singularity run -B data.sqsh:/input-data:image-src=/ mycontainer.sif`.
"#,
        grouped(u128::from(TICKETS)),
    ))
    .text(&format!(
        r#"
**What a shuffle buffer mixes.** Read in order, shards give their samples in the order they were written, and that order often means something: by date, by customer, by class. A **shuffle buffer** of k samples holds k; each time it gives one out, it picks one of the k at random and puts the next sample from the stream in its place. It costs k samples of memory and no random reads. It does not shuffle the epoch: a sample can come out at most k − 1 places earlier than it went in (it cannot leave before it has been read), and it waits on average about k draws, so samples stay near where they were, give or take about k. On a stream of 4 096 tickets sorted into 8 classes of 512, the program on this server measured:

```
{SHUFFLE_RUN}
```

"Mixed" counts batches of 64 in which no class has more than 16, a quarter. Up to a buffer of 1 024, a quarter of the stream, no batch is mixed: each batch has more than 16 of one class, though at 1 024 it touches about six. A buffer of half the stream mixes 47 of the 64 batches, and only the whole stream, a full shuffle in memory, mixes 63. The way out is to break the order before the buffer: shards in a random order, several read at once.
"#
    ))
    .figure(
        fig("dl-shuffle"),
        "4 096 tickets of 8 classes, sorted by class, through a shuffle buffer, in batches of 64: a column is a batch, a row a class; a shaded cell means the class is in the batch, a dark one that it has more than 16 of the 64. With no shards open the stream is one sorted file, read in order; otherwise it is cut into 64 shards of 64 tickets (each of one class), taken in a random order, so many open at once, one ticket from each in turn. The buffer and the shards' order use a fixed seed, as a model.",
    )
    .goal(
        "mixed",
        &format!(
            "Keep the buffer at 1 (no buffer). Find the fewest shards open at once that make at least {MIXED_GOAL} of the 64 batches mixed."
        ),
        fig("dl-shuffle"),
        "buffer=1&fewest=1",
        &format!(
            "{open_goal} shards. With {} open, {} of 64 batches are mixed: each batch takes {} tickets from each of {} shards, and when three of those shards hold the same class, that class has 24 of the 64. With {open_goal} open, each batch takes 4 tickets from each of {open_goal} shards, and {} of 64 are mixed, with no buffer at all; the sorted file needed a buffer of the whole stream for {}.
\nNow add a buffer of 64 at {open_goal} shards: {} of 64. The buffer draws at random, while taking turns among the shards is exactly even, so here a small buffer makes the mix noticeably worse (48 mixed batches of 64 instead of all 64). Sharded loaders work this way: a new random order of shards every epoch, many shards read at once (across the workers, and several in each), and a buffer of a few thousand to break up what is left. Best of all is shards written in a random order, which costs one shuffle in the job that writes them.",
            open_goal / 2,
            at_half.mixed,
            SBATCH / (open_goal / 2),
            open_goal / 2,
            at_goal.mixed,
            SORTED_FULL_MIXED,
            at_goal_buf.mixed,
        ),
    )
    .hint("Leave the buffer at 1 and move the shards slider up one stop at a time.")
    .number(
        "earliest",
        &format!(
            "Tickets from 3 million, sorted by date, stream through a shuffle buffer of {} tickets. At most how many places earlier than its place in the stream can a ticket come out?",
            grouped(u128::from(BUFFER_Q)),
        ),
        (BUFFER_Q - 1) as f64,
        "places",
        &format!(
            "{}. When output number t is drawn, the buffer holds tickets read up to number t + k − 1, so a ticket at place i can leave no earlier than place i − (k − 1). The run above shows it: with a buffer of 1 024 the most any ticket moved earlier was 1 023.
\nLater there is no bound: a ticket can stay in the buffer for any number of draws, though rarely for many more than k. So a week of tickets sorted by date stays in the same few weeks of the epoch, and a model that sees the epoch in that order learns the dates' order too.",
            grouped(u128::from(BUFFER_Q - 1)),
        ),
    )
    .hint("At output t, which tickets can be in the buffer at all?")
    .text(
        r#"
**More than one GPU: each rank its own share.** With data parallelism, the next lesson, each GPU is a **rank**: one process with its own model copy and its own loader, and the ranks must not train on the same samples. `torch.utils.data.distributed.DistributedSampler` gives each rank a share. From its source at v2.15.0, with `shuffle=True`, `seed=0` and `drop_last=False` as defaults:

```python
# without drop_last, a rank's count rounds up
self.num_samples = math.ceil(len(self.dataset) / self.num_replicas)
self.total_size = self.num_samples * self.num_replicas
# in __iter__:
g = torch.Generator()
g.manual_seed(self.seed + self.epoch)
indices = torch.randperm(len(self.dataset), generator=g).tolist()
padding_size = self.total_size - len(indices)
if padding_size <= len(indices):
    indices += indices[:padding_size]
...
indices = indices[self.rank : self.total_size : self.num_replicas]
```

Every rank gets the same count, so that every rank runs the same number of steps (lesson 3 shows why they must). To make the count divide, the list is **padded** with its own first indices, and those samples are seen twice in the epoch; with `drop_last=True` it is cut instead (`indices = indices[: self.total_size]`, the count rounded down). Then each rank takes every R-th index from its own rank on.

The order depends on `self.seed + self.epoch`, and `self.epoch` changes only when you call `sampler.set_epoch(epoch)`. The documentation says to call it "at the beginning of each epoch", before making the loader's iterator; forget it, and every epoch repeats the first one's order. The program on this server re-implements the padding and the stride with its own permutation (not `torch.randperm`'s, so the indices differ from PyTorch's), for 10 samples on 4 ranks:

```
n=10 ranks=4 epoch 0: [[6, 8, 0], [3, 1, 5], [2, 4, 6], [9, 7, 3]]
n=10 ranks=4 epoch 1: [[4, 9, 7], [2, 3, 5], [8, 0, 4], [1, 6, 2]]
```

12 slots for 10 samples: indices 6 and 3, the first two of the permutation, are padding, and each is seen by two ranks. On one node, R ranks with W workers each are R × (W + 1) processes sharing its cores: 4 GPUs with 7 workers each need 32 processes. And for reproducible runs, the note "Reproducibility" gives each worker its seeds (at v2.15.0 a worker already seeds PyTorch and Python's `random` with `base_seed + worker_id`, and NumPy's global generator from the same two numbers; other libraries' generators are not seeded, and the note's `seed_worker` makes the seeding explicit):

```python
def seed_worker(worker_id):
    worker_seed = torch.initial_seed() % 2**32
    numpy.random.seed(worker_seed)
    random.seed(worker_seed)

g = torch.Generator()
g.manual_seed(0)

DataLoader(train_dataset, batch_size=batch_size, num_workers=num_workers,
           worker_init_fn=seed_worker, generator=g)
```
"#,
    )
    .figure(
        fig("dl-sampler"),
        "DistributedSampler's partition, re-implemented from its source at v2.15.0: shuffle, pad with the first indices to a multiple of the ranks, then rank r takes every R-th from r. The shuffle is this lesson's own (a fixed generator seeded with seed + epoch), not torch.randperm's, so the numbers differ from PyTorch's, while the padding and striding do not. Next epoch moves the training loop on; the toggle says whether it calls set_epoch.",
    )
    .goal(
        "forget",
        "With 4 ranks, choose a data set size that needs 3 padded indices. Then switch set_epoch off and go on to epoch 2, so that every rank sees epoch 1's indices again.",
        fig("dl-sampler"),
        "ranks=4&padded=3&epoch=2&repeat=1",
        "Any n that leaves 1 over a multiple of 4, such as 9, 13 or 17: 13 samples make 4 a rank, 16 slots, 3 of them padding. Three samples are seen twice an epoch, each by two ranks: a padded index lands on another rank than its first copy unless n is a multiple of R, when there is no padding.
\nWithout set_epoch, the sampler's epoch stays 0, the generator is seeded with the same seed + 0, and the permutation is the same every epoch. Training still runs and the loss still falls, but every epoch shows the samples in the same order, in the same batches; nothing warns you. The cost of the padding is small at n in the millions; the cost of the repeated order is a quieter version of the sorted stream.",
    )
    .hint("13 = 3 × 4 + 1 needs 16 slots. Then turn the toggle off before pressing next epoch twice.")
    .task(&format!(
        r#"
Size a DataLoader on laptopone (Linux, 8 cores and 16 threads, RTX 3050 Ti) with PyTorch 2.15.0, installed as in the last lesson (`python3 -m venv .venv`, `source .venv/bin/activate`, `pip3 install torch torchvision`). Save this as `loader.py`:

```python
{SCRIPT}
```

Run `python3 loader.py`. Write down: one ticket's CPU time (the first line); the samples a second for each number of workers, and where the curve stops rising against the 8 cores; epoch 0 against epoch 1 for each (the difference is the workers' start-up, which `persistent_workers=True` pays once); and the prefetch factor's effect at 6 workers. Then compute, from the first line, the workers that a model of 3 200 tickets a second would need, and compare with the curve.

On laptopthree (4 cores, 8 threads, no Nvidia GPU) install the CPU wheel, `pip3 install torch torchvision --index-url https://download.pytorch.org/whl/cpu`, and run the same script: it runs on the CPU, `pin_memory` is off, and the curve should stop near its 4 cores. On the Mac, `pip3 install torch torchvision`; there the workers are started with spawn, and on Linux with Python 3.14 by the fork server; both are why the script's work sits under `if __name__ == "__main__":`, and why epoch 0's start-up is longer.
"#
    ))
    .text(
        r#"
**What you can do now**

- Say why loading is CPU work and I/O, and why PyTorch's workers are processes.
- Follow an index from the sampler to a worker and a batch back, and say what `prefetch_factor`, `in_order`, `persistent_workers` and `pin_memory` change.
- Size the workers from the model's rate and the CPU seconds a sample, against the cores that are free, and count the batches and bytes in flight.
- Say what each start method copies, and know when Arrow or NumPy buffers save the copy (fork) and when only a path opened in each worker does (forkserver, spawn).
- Count the requests of an epoch as files or as shards, choose a shard size that makes the epoch bound by bandwidth, and time a loader without being fooled by the page cache.
- Say what a shuffle buffer of k mixes and what it does not, and mix sharded data with random shard order and several open shards.
- Predict DistributedSampler's partition and padding, and never forget `set_epoch`.

Next: Data parallelism: averaging gradients.
"#,
    )
}

/// The simulations the lesson's text quotes, run once.
#[derive(Debug)]
struct Sims {
    fed: Workers,
    short: Workers,
    p1: Workers,
    at3: Workers,
}

fn sims() -> &'static Sims {
    static SIMS: OnceLock<Sims> = OnceLock::new();
    SIMS.get_or_init(|| {
        let needed = (MODEL_RATE * TICKET_MS / 1000.0).ceil();
        let with = |w: f64| fig("dl-workers").set("workers", w);
        Sims {
            fed: Workers::new(&with(needed)),
            short: Workers::new(&with(needed - 1.0)),
            p1: Workers::new(&with(needed).set("prefetch", 1)),
            at3: Workers::new(&fig("dl-workers").set("cost", 3)),
        }
    })
}

// What the figures share.

const MIB: f64 = 1024.0 * 1024.0;
const GIB: f64 = 1024.0 * MIB;

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// `value` to at most `places` decimals, no trailing zeros, a true minus.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        return "0".to_owned();
    }
    text.replace('-', "−")
}

/// A share as a percentage, to one decimal: "12.5%".
fn pct(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 1))
}

/// A time in seconds as people say it: "16.7 s", "2.6 h".
fn secs(s: f64) -> String {
    if s >= 7200.0 {
        format!("{} h", tidy(s / 3600.0, 1))
    } else if s >= 120.0 {
        format!("{} min", tidy(s / 60.0, 1))
    } else if s >= 1.0 {
        format!("{} s", tidy(s, 1))
    } else {
        format!("{} ms", tidy(s * 1000.0, 1))
    }
}

/// A time in ms: "53.9 ms".
fn ms_text(value: f64) -> String {
    format!("{} ms", tidy(value, 1))
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// A small fixed generator (splitmix64), the same as the server's program.
#[derive(Clone, Debug)]
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// A batch's cost against the stated one: 0.5 to 1.5, fixed by its index.
fn factor(index: u64) -> f64 {
    let mut rng = Rng(index);
    0.5 + (rng.next() % 1001) as f64 / 1000.0
}

// The workers, the queues and the GPU.

/// Cores the workers share (8, less one for the main process).
const FREE_CORES: u32 = 7;
/// The simulation's length and the start of its measurement, in ms.
const SIM_END: usize = 24_000;
const SIM_FROM: usize = 4_000;
/// The last stretch drawn as a strip, in ms.
const STRIP_MS: usize = 2_000;
/// Most workers the slider offers.
const MAX_WORKERS: u32 = 16;
/// The model's rates the figure offers, samples a second.
const RATES: [f64; 3] = [1600.0, 3200.0, 6400.0];
/// The GPU waits less than this share: fed.
const FED: f64 = 0.02;

/// What one setting gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    /// Samples a second delivered to the GPU.
    pub thr: f64,
    /// The share of time the GPU waits.
    pub idle: f64,
    /// Finished batches waiting for the GPU, on average and at most.
    pub wait_mean: f64,
    pub wait_max: usize,
    /// The GPU's busy share in each 20 ms of the last two seconds.
    pub strip: Vec<f64>,
}

/// One DataLoader setting, simulated.
pub fn simulate(workers: u32, cost_ms: f64, prefetch: u32, rate: f64) -> Run {
    use std::collections::{BTreeSet, VecDeque};
    let b = BATCH as f64;
    let step = b / rate * 1000.0;
    let w = workers as usize;
    let mut run = Run::default();
    let mut strip = vec![0.0; STRIP_MS / 20];
    let window = (SIM_END - SIM_FROM) as f64;
    let mut done = 0.0;
    if w == 0 {
        // The main process loads, then trains: in turns.
        let (mut t, mut n, mut idle) = (0.0, 0u64, 0.0);
        while t < SIM_END as f64 {
            let load = b * cost_ms * factor(n);
            let (s, e) = (t + load, t + load + step);
            for (k, cell) in strip.iter_mut().enumerate() {
                let a = (SIM_END - STRIP_MS + 20 * k) as f64;
                *cell += ((e.min(a + 20.0) - s.max(a)).max(0.0)) / 20.0;
            }
            let from = SIM_FROM as f64;
            let end = SIM_END as f64;
            done += ((e.min(end) - s.max(from)).max(0.0)) / step;
            idle += (s.min(end) - t.max(from)).max(0.0);
            t = e;
            n += 1;
        }
        run.thr = done * b / window * 1000.0;
        run.idle = idle / window;
        run.strip = strip;
        return run;
    }
    let mut queues: Vec<VecDeque<u64>> = vec![VecDeque::new(); w];
    let mut job: Vec<Option<(u64, f64)>> = vec![None; w];
    let mut ready: BTreeSet<u64> = BTreeSet::new();
    let (mut send, mut rcvd, mut turn) = (0u64, 0u64, 0usize);
    let mut put = |queues: &mut [VecDeque<u64>], send: &mut u64| {
        queues[turn].push_back(*send);
        *send += 1;
        turn = (turn + 1) % w;
    };
    for _ in 0..prefetch as usize * w {
        put(&mut queues, &mut send);
    }
    let mut gpu_left = 0.0_f64;
    let (mut idle, mut wsum) = (0.0, 0.0);
    for t in 0..SIM_END {
        for (slot, queue) in job.iter_mut().zip(queues.iter_mut()) {
            if slot.is_none()
                && let Some(i) = queue.pop_front()
            {
                *slot = Some((i, b * cost_ms * factor(i)));
            }
        }
        let active = job.iter().filter(|j| j.is_some()).count() as f64;
        let speed = (f64::from(FREE_CORES) / active.max(1.0)).min(1.0);
        for slot in &mut job {
            if let Some((i, left)) = *slot {
                if left - speed <= 1e-9 {
                    ready.insert(i);
                    *slot = None;
                } else {
                    *slot = Some((i, left - speed));
                }
            }
        }
        let mut busy = 0.0;
        let mut dt = 1.0_f64;
        while dt > 1e-12 {
            if gpu_left > 1e-12 {
                let used = gpu_left.min(dt);
                gpu_left -= used;
                dt -= used;
                busy += used;
                if t >= SIM_FROM {
                    done += used / step;
                }
            } else if ready.remove(&rcvd) {
                rcvd += 1;
                gpu_left = step;
                put(&mut queues, &mut send);
            } else {
                break;
            }
        }
        if t >= SIM_FROM {
            idle += 1.0 - busy;
            wsum += ready.len() as f64;
            run.wait_max = run.wait_max.max(ready.len());
        }
        if t >= SIM_END - STRIP_MS {
            strip[(t - (SIM_END - STRIP_MS)) / 20] += busy / 20.0;
        }
    }
    run.thr = done * b / window * 1000.0;
    run.idle = idle / window;
    run.wait_mean = wsum / window;
    run.strip = strip;
    run
}

/// A DataLoader on laptopone's cores feeding a GPU.
#[derive(Clone, Debug)]
pub struct Workers {
    workers: u32,
    /// The CPU cost of a ticket in half milliseconds.
    halves: u32,
    prefetch: u32,
    rate: usize,
    /// Every number of workers from 0 to 16 at these settings.
    curve: Vec<Run>,
}

impl Workers {
    pub fn new(spec: &FigureSpec) -> Self {
        let rate = RATES
            .iter()
            .position(|r| is(&spec.number("rate", 3200.0).to_string(), *r))
            .unwrap_or(1);
        let mut f = Self {
            workers: stop(spec.number("workers", 2.0), 0, MAX_WORKERS),
            halves: stop(spec.number("cost", TICKET_MS) * 2.0, 1, 12),
            prefetch: stop(spec.number("prefetch", 2.0), 1, 8),
            rate,
            curve: Vec::new(),
        };
        f.refresh();
        f
    }

    fn cost(&self) -> f64 {
        f64::from(self.halves) / 2.0
    }

    fn refresh(&mut self) {
        self.curve = (0..=MAX_WORKERS)
            .map(|w| simulate(w, self.cost(), self.prefetch, RATES[self.rate]))
            .collect();
    }

    pub fn current(&self) -> &Run {
        &self.curve[self.workers as usize]
    }

    fn fed(&self, w: u32) -> bool {
        self.curve[w as usize].idle < FED
    }

    /// The fewest workers that keep the GPU fed.
    fn fewest(&self) -> bool {
        self.workers > 0 && self.fed(self.workers) && !self.fed(self.workers - 1)
    }

    /// The best throughput any number of workers gives here.
    fn best(&self) -> f64 {
        self.curve.iter().map(|r| r.thr).fold(0.0, f64::max)
    }

    /// The most the free cores can supply, or the model take: samples a
    /// second.
    pub fn cap(&self) -> f64 {
        let cores = f64::from(FREE_CORES) / (self.cost() / 1000.0);
        cores.min(RATES[self.rate])
    }

    /// The fewest workers within 3% of that cap.
    pub fn wall_at(&self) -> u32 {
        let cap = self.cap();
        (0..=MAX_WORKERS)
            .find(|&w| self.curve[w as usize].thr >= 0.97 * cap)
            .unwrap_or(MAX_WORKERS)
    }

    /// At the fewest workers within 3% of the best, while the GPU waits.
    fn wall(&self) -> bool {
        self.workers == self.wall_at() && !self.fed(self.workers)
    }
}

impl Figure for Workers {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let r = self.current();
        let mut svg = Svg::new();
        svg.rect((8.0, 18.0, 64.0, 44.0), 6.0, "lf-c3");
        svg.text((40.0, 36.0), "lf-mid lf-small lf-bold", "sampler");
        svg.text((40.0, 52.0), "lf-mid lf-small", "indices");
        svg.arrow((72.0, 40.0), (90.0, 40.0), "lf-line");
        if self.workers == 0 {
            svg.rect((94.0, 18.0, 150.0, 44.0), 4.0, "lf-box");
            svg.text((169.0, 36.0), "lf-mid lf-small", "no workers: the main");
            svg.text((169.0, 52.0), "lf-mid lf-small", "process loads, in turns");
        }
        for k in 0..self.workers {
            let (col, row) = (f64::from(k % 8), f64::from(k / 8));
            let class = if k < FREE_CORES {
                "lf-c1"
            } else {
                "lf-fill-warn"
            };
            svg.rect(
                (94.0 + 19.0 * col, 18.0 + 24.0 * row, 16.0, 20.0),
                3.0,
                class,
            );
        }
        svg.arrow((248.0, 40.0), (264.0, 40.0), "lf-line");
        svg.rect((266.0, 18.0, 58.0, 44.0), 6.0, "lf-box");
        svg.text((295.0, 36.0), "lf-mid lf-small", "waiting");
        svg.text(
            (295.0, 52.0),
            "lf-mid lf-small lf-bold",
            &tidy(r.wait_mean, 1),
        );
        svg.arrow((324.0, 40.0), (338.0, 40.0), "lf-line");
        svg.rect((340.0, 18.0, 52.0, 44.0), 6.0, "lf-c2");
        svg.text((366.0, 36.0), "lf-mid lf-small lf-bold", "GPU");
        svg.text(
            (366.0, 52.0),
            "lf-mid lf-small",
            &grouped(RATES[self.rate] as u128),
        );
        let over = self.workers.saturating_sub(FREE_CORES);
        svg.text(
            (94.0, 80.0),
            "lf-small lf-muted",
            &if over > 0 {
                format!(
                    "{} workers share {FREE_CORES} cores ({over} over)",
                    self.workers
                )
            } else {
                format!(
                    "{} on {FREE_CORES} free cores",
                    counted_workers(self.workers)
                )
            },
        );
        // The GPU over the last two seconds.
        let (x0, x1) = (44.0, 392.0);
        svg.text((8.0, 111.0), "lf-small lf-bold", "GPU");
        svg.rect((x0, 96.0, x1 - x0, 22.0), 0.0, "lf-box");
        let w = (x1 - x0) / r.strip.len() as f64;
        for (k, busy) in r.strip.iter().enumerate() {
            let h = 22.0 * busy.clamp(0.0, 1.0);
            if h > 0.2 {
                svg.rect((x0 + w * k as f64, 118.0 - h, w, h), 0.0, "lf-c2");
            }
        }
        svg.text(
            (x0, 132.0),
            "lf-small lf-muted",
            "the GPU's busy share, last 2 s",
        );
        let lines = [
            format!(
                "delivered: {}/s of the model's {}/s",
                grouped(r.thr.round() as u128),
                grouped(RATES[self.rate] as u128)
            ),
            format!(
                "GPU waits {} of the time; at most {} in flight",
                pct(r.idle),
                counted((self.workers * self.prefetch) as usize, "batch", "batches")
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 154.0 + 18.0 * k as f64), "lf-small", line);
        }
        // Throughput against workers.
        let (y0, y1) = (196.0, 300.0);
        let top = RATES[self.rate].max(self.best()) * 1.05;
        let y = |v: f64| y1 - (y1 - y0) * v / top;
        let bw = (x1 - x0) / 17.0;
        for (k, run) in self.curve.iter().enumerate() {
            let class = if k == self.workers as usize {
                "lf-on"
            } else {
                "lf-c1"
            };
            let h = y1 - y(run.thr);
            if h > 0.2 {
                svg.rect(
                    (x0 + bw * k as f64 + 2.0, y(run.thr), bw - 4.0, h),
                    0.0,
                    class,
                );
            }
        }
        svg.line((x0, y1), (x1, y1), "lf-line");
        svg.line(
            (x0, y(RATES[self.rate])),
            (x1, y(RATES[self.rate])),
            "lf-accent-line lf-dash",
        );
        svg.text(
            (x0, y(RATES[self.rate]) - 4.0),
            "lf-small lf-accent",
            "the model's rate",
        );
        svg.text((8.0, y1), "lf-small lf-muted", "0");
        for k in [0usize, 4, 8, 12, 16] {
            svg.text(
                (x0 + bw * (k as f64 + 0.5), y1 + 14.0),
                "lf-mid lf-small",
                &k.to_string(),
            );
        }
        svg.text((x1, y1 + 28.0), "lf-end lf-small lf-muted", "workers");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "workers",
                "Workers",
                (0.0, f64::from(MAX_WORKERS), 1.0),
                f64::from(self.workers),
                self.workers.to_string(),
            ),
            slider(
                "cost",
                "CPU a ticket",
                (0.5, 6.0, 0.5),
                self.cost(),
                format!("{} ms", tidy(self.cost(), 1)),
            ),
            slider(
                "prefetch",
                "Prefetch factor",
                (1.0, 8.0, 1.0),
                f64::from(self.prefetch),
                self.prefetch.to_string(),
            ),
            pick(
                "rate",
                "Model's rate",
                &["1 600/s", "3 200/s", "6 400/s"],
                self.rate,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("workers") {
            self.workers = stop(v, 0, MAX_WORKERS);
        }
        let mut changed = false;
        if let Some(v) = action.set("cost") {
            self.halves = stop(v * 2.0, 1, 12);
            changed = true;
        }
        if let Some(v) = action.set("prefetch") {
            self.prefetch = stop(v, 1, 8);
            changed = true;
        }
        if let Some(i) = action.picked("rate") {
            self.rate = i.min(RATES.len() - 1);
            changed = true;
        }
        if changed {
            self.refresh();
        }
    }

    fn readout(&self) -> String {
        let r = self.current();
        format!(
            "With {} at {} ms of CPU a ticket and a prefetch factor of {}, the loader delivers {} tickets a second against the model's {}; the GPU waits {} of the time, {} finished batches wait on average (at most {}), and at most {} are in flight.",
            counted_workers(self.workers),
            tidy(self.cost(), 1),
            self.prefetch,
            grouped(r.thr.round() as u128),
            grouped(RATES[self.rate] as u128),
            pct(r.idle),
            tidy(r.wait_mean, 1),
            r.wait_max,
            counted((self.workers * self.prefetch) as usize, "batch", "batches"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "workers" => is(want, f64::from(self.workers)),
            "cost" => is(want, self.cost()),
            "prefetch" => is(want, f64::from(self.prefetch)),
            "rate" => is(want, RATES[self.rate]),
            "fewest" => flag(want, self.fewest()),
            "wall" => flag(want, self.wall()),
            _ => false,
        })
    }
}

/// "1 worker", "7 workers".
fn counted_workers(n: u32) -> String {
    counted(n as usize, "worker", "workers")
}

// Files against shards.

/// A ticket's bytes on storage.
const SAMPLE_BYTES: f64 = 4096.0;
/// Tickets a request: a file each, or shards.
const SHARDS: [u64; 5] = [1, 100, 1000, 10_000, 100_000];
/// Connections the slider offers: 2 to the power 0 to 6.
const MAX_CONN_EXP: u32 = 6;

/// A store: first byte in ms, MiB/s a request, MiB/s in all.
#[derive(Clone, Copy, Debug)]
struct Store {
    name: &'static str,
    first_ms: f64,
    per_request: f64,
    link: f64,
}

const STORES: [Store; 2] = [
    Store {
        name: "object storage",
        first_ms: 50.0,
        per_request: 100.0,
        link: 1000.0,
    },
    Store {
        name: "local SSD",
        first_ms: 0.1,
        per_request: 1000.0,
        link: 2000.0,
    },
];

/// An epoch's two times, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Epoch {
    pub requests: f64,
    pub link: f64,
}

impl Epoch {
    pub fn total(&self) -> f64 {
        self.requests.max(self.link)
    }

    pub fn by_link(&self) -> bool {
        self.link >= self.requests
    }
}

/// Reading an epoch as files or as shards.
#[derive(Clone, Debug)]
pub struct Storage {
    shard: usize,
    conn_exp: u32,
    store: usize,
}

impl Storage {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            shard: stop(spec.number("shard", 0.0), 0, SHARDS.len() as u32 - 1) as usize,
            conn_exp: stop(spec.number("conns", 0.0), 0, MAX_CONN_EXP),
            store: stop(spec.number("store", 0.0), 0, 1) as usize,
        }
    }

    fn conns(&self) -> u32 {
        1 << self.conn_exp
    }

    /// One request's time in ms, for a store and a shard.
    pub fn request_ms(store: usize, shard: usize) -> f64 {
        let s = STORES[store];
        s.first_ms + SHARDS[shard] as f64 * SAMPLE_BYTES / MIB / s.per_request * 1000.0
    }

    /// The epoch for a store, connections and shard.
    pub fn at(store: usize, conns: u32, shard: usize) -> Epoch {
        let requests = TICKETS.div_ceil(SHARDS[shard]) as f64;
        Epoch {
            requests: requests * Self::request_ms(store, shard) / 1000.0 / f64::from(conns),
            link: TICKETS as f64 * SAMPLE_BYTES / MIB / STORES[store].link,
        }
    }

    pub fn epoch(&self) -> Epoch {
        Self::at(self.store, self.conns(), self.shard)
    }

    fn smallest(&self) -> bool {
        self.epoch().by_link()
            && (self.shard == 0 || !Self::at(self.store, self.conns(), self.shard - 1).by_link())
    }
}

impl Figure for Storage {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let e = self.epoch();
        let shard = SHARDS[self.shard];
        let requests = TICKETS.div_ceil(shard);
        let store = STORES[self.store];
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "{} tickets of 4 KiB, {} an epoch, on {}",
                grouped(u128::from(TICKETS)),
                bytes(TICKETS as f64 * SAMPLE_BYTES),
                store.name
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "{} of {} each, on {}",
                counted(requests as usize, "request", "requests"),
                bytes(shard as f64 * SAMPLE_BYTES),
                counted(self.conns() as usize, "connection", "connections")
            ),
        );
        // Log scale, 0.01 s to 1 000 000 s.
        let (x0, x1) = (96.0, 392.0);
        let x = |s: f64| x0 + (x1 - x0) * ((s.max(0.01)).log10() + 2.0) / 8.0;
        for (k, (name, v)) in [("requests", e.requests), ("link", e.link)]
            .iter()
            .enumerate()
        {
            let y = 54.0 + 46.0 * k as f64;
            let bound = if *name == "link" {
                e.by_link()
            } else {
                !e.by_link()
            };
            svg.text((8.0, y + 12.0), "lf-small lf-bold", name);
            svg.text((8.0, y + 28.0), "lf-small", &secs(*v));
            svg.rect((x0, y, x1 - x0, 30.0), 0.0, "lf-box");
            svg.rect(
                (x0, y + 4.0, (x(*v) - x0).max(1.0), 22.0),
                0.0,
                if bound { "lf-on" } else { "lf-c1" },
            );
        }
        for (k, label) in ["0.01 s", "1 s", "100 s", "10⁴ s", "10⁶ s"]
            .iter()
            .enumerate()
        {
            let at = x0 + (x1 - x0) * k as f64 / 4.0;
            svg.line((at, 146.0), (at, 150.0), "lf-line");
            let class = match k {
                0 => "lf-small lf-muted",
                4 => "lf-end lf-small lf-muted",
                _ => "lf-mid lf-small lf-muted",
            };
            svg.text((at, 164.0), class, label);
        }
        svg.line((x0, 146.0), (x1, 146.0), "lf-line");
        // One request.
        let rq = Self::request_ms(self.store, self.shard);
        let wait = store.first_ms / rq;
        svg.text((8.0, 196.0), "lf-small lf-bold", "a request");
        svg.rect((x0, 182.0, (x1 - x0) * wait, 22.0), 0.0, "lf-c3");
        svg.rect(
            (x0 + (x1 - x0) * wait, 182.0, (x1 - x0) * (1.0 - wait), 22.0),
            0.0,
            "lf-c2",
        );
        svg.text(
            (x0, 220.0),
            "lf-small",
            &format!(
                "{} of {}: {} waiting for the first byte",
                ms_text(store.first_ms),
                ms_text(rq),
                pct(wait)
            ),
        );
        svg.text(
            (8.0, 256.0),
            "lf-small lf-bold",
            &format!(
                "epoch: {}, bound by the {}",
                secs(e.total()),
                if e.by_link() { "link" } else { "requests" }
            ),
        );
        svg.text(
            (8.0, 276.0),
            "lf-small lf-muted",
            "dark bar: the longer time, which sets the epoch",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "shard",
                "Tickets a request",
                &["1 (a file each)", "100", "1 000", "10 000", "100 000"],
                self.shard,
            ),
            slider(
                "conns",
                "Connections",
                (0.0, f64::from(MAX_CONN_EXP), 1.0),
                f64::from(self.conn_exp),
                self.conns().to_string(),
            ),
            pick(
                "store",
                "Store",
                &["object storage", "local SSD"],
                self.store,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("shard") {
            self.shard = i.min(SHARDS.len() - 1);
        }
        if let Some(v) = action.set("conns") {
            self.conn_exp = stop(v, 0, MAX_CONN_EXP);
        }
        if let Some(i) = action.picked("store") {
            self.store = i.min(1);
        }
    }

    fn readout(&self) -> String {
        let e = self.epoch();
        format!(
            "Reading {} tickets from {} as {} on {} takes {} for the requests and {} for the link, so the epoch takes {}, bound by the {}.",
            grouped(u128::from(TICKETS)),
            STORES[self.store].name,
            counted(
                TICKETS.div_ceil(SHARDS[self.shard]) as usize,
                "request",
                "requests"
            ),
            counted(self.conns() as usize, "connection", "connections"),
            secs(e.requests),
            secs(e.link),
            secs(e.total()),
            if e.by_link() { "link" } else { "requests" },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "store" => is(want, self.store as f64),
            "conns" => is(want, f64::from(self.conns())),
            "shard" => is(want, SHARDS[self.shard] as f64),
            "smallest" => flag(want, self.smallest()),
            "link" => flag(want, self.epoch().by_link()),
            _ => false,
        })
    }
}

// A shuffle buffer over a sorted stream.

/// The stream: tickets, classes, and a batch.
const ITEMS: usize = 4096;
const CLASSES: usize = 8;
const PER_CLASS: usize = ITEMS / CLASSES;
const SBATCH: usize = 64;
/// Tickets a shard of the stream.
const SHARD_LEN: usize = 64;
/// The slider's stops for shards open at once: 0 is one sorted file,
/// then 2 to the power stop − 1, up to 32.
const MAX_OPEN_STOP: u32 = 6;
/// A batch is mixed when no class has more than this.
const QUARTER: usize = SBATCH / 4;
/// The goal: this many mixed batches of 64.
const MIXED_GOAL: usize = 60;
/// The stop that answers the goal: 16 shards open.
const OPEN_GOAL_STOP: u32 = 5;
/// Mixed batches from the sorted file through a buffer of all 4 096.
const SORTED_FULL_MIXED: usize = 63;
/// The largest buffer is 2 to this power: the whole stream.
const MAX_BUF_EXP: u32 = 12;
const SEED: u64 = 42;

/// A stream through a shuffle buffer of `k` items.
fn buffered(input: &[usize], k: usize, seed: u64) -> Vec<usize> {
    let mut rng = Rng(seed);
    let mut buf: Vec<usize> = Vec::with_capacity(k);
    let mut out = Vec::with_capacity(input.len());
    let mut next = input.iter();
    for x in next.by_ref().take(k) {
        buf.push(*x);
    }
    while !buf.is_empty() {
        let at = rng.below(buf.len());
        out.push(buf[at]);
        match next.next() {
            Some(x) => buf[at] = *x,
            None => {
                buf.swap_remove(at);
            }
        }
    }
    out
}

/// The stream as shards in a random order, `open` at once, in turn.
fn sharded(seed: u64, open: usize) -> Vec<usize> {
    let count = ITEMS / SHARD_LEN;
    let mut order: Vec<usize> = (0..count).collect();
    let mut rng = Rng(seed ^ 0x5eed);
    for i in (1..count).rev() {
        let j = rng.below(i + 1);
        order.swap(i, j);
    }
    let mut out = Vec::with_capacity(ITEMS);
    for group in order.chunks(open) {
        for j in 0..SHARD_LEN {
            for &s in group {
                out.push(s * SHARD_LEN + j);
            }
        }
    }
    out
}

/// What a stream through a buffer gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Mix {
    /// Per batch, the tickets of each class.
    pub counts: Vec<[usize; CLASSES]>,
    /// Batches with no class over a quarter.
    pub mixed: usize,
    /// Mean classes a batch.
    pub classes: f64,
    /// Mean |places moved| between being read and coming out.
    pub moved: f64,
    /// Most places any ticket came out earlier than it was read.
    pub earliest: usize,
}

/// A stream sorted by class through a shuffle buffer.
#[derive(Clone, Debug)]
pub struct Shuffle {
    exp: u32,
    /// 0: one sorted file; s: 2 to the power s − 1 shards open.
    open: u32,
}

impl Shuffle {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            exp: stop(spec.number("buffer", 0.0), 0, MAX_BUF_EXP),
            open: stop(spec.number("open", 0.0), 0, MAX_OPEN_STOP),
        }
    }

    fn buffer(&self) -> usize {
        1 << self.exp
    }

    /// Shards open at once, or none for the sorted file.
    fn shards(stop: u32) -> Option<usize> {
        (stop > 0).then(|| 1 << (stop - 1))
    }

    fn source(&self) -> String {
        match Self::shards(self.open) {
            None => "one file sorted by class".to_owned(),
            Some(n) => format!("64 shards in a random order, {} open at once", n),
        }
    }

    pub fn run(&self) -> Mix {
        Self::mix(Self::shards(self.open), self.buffer())
    }

    fn mix(open: Option<usize>, k: usize) -> Mix {
        let input: Vec<usize> = match open {
            Some(n) => sharded(SEED, n),
            None => (0..ITEMS).collect(),
        };
        let out = buffered(&input, k, SEED);
        let mut read_at = vec![0usize; ITEMS];
        for (i, &x) in input.iter().enumerate() {
            read_at[x] = i;
        }
        let (mut moved, mut earliest) = (0.0, 0usize);
        for (o, &x) in out.iter().enumerate() {
            let i = read_at[x];
            moved += (o as f64 - i as f64).abs();
            earliest = earliest.max(i.saturating_sub(o));
        }
        let counts: Vec<[usize; CLASSES]> = out
            .chunks(SBATCH)
            .map(|b| {
                let mut c = [0; CLASSES];
                for &x in b {
                    c[x / PER_CLASS] += 1;
                }
                c
            })
            .collect();
        let mixed = counts
            .iter()
            .filter(|c| c.iter().all(|&n| n <= QUARTER))
            .count();
        let classes = counts
            .iter()
            .map(|c| c.iter().filter(|&&n| n > 0).count())
            .sum::<usize>() as f64
            / counts.len() as f64;
        Mix {
            counts,
            mixed,
            classes,
            moved: moved / ITEMS as f64,
            earliest,
        }
    }

    /// The fewest shards open that mix the goal's batches, at this buffer.
    fn fewest(&self) -> bool {
        self.open > 0
            && self.run().mixed >= MIXED_GOAL
            && Self::mix(Self::shards(self.open - 1), self.buffer()).mixed < MIXED_GOAL
    }
}

impl Figure for Shuffle {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let m = self.run();
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "batches of 64, in the order the loader gives them",
        );
        let (x0, y0, ch) = (58.0, 24.0, 17.0);
        let cw = (392.0 - x0) / m.counts.len() as f64;
        for c in 0..CLASSES {
            let y = y0 + ch * c as f64;
            svg.text((8.0, y + 12.5), "lf-small", &format!("class {}", c + 1));
            svg.rect((x0, y, 392.0 - x0, ch - 2.0), 0.0, "lf-box");
        }
        for (b, counts) in m.counts.iter().enumerate() {
            for (c, &n) in counts.iter().enumerate() {
                if n > 0 {
                    let class = if n > QUARTER { "lf-on" } else { "lf-c1" };
                    svg.rect(
                        (
                            ((x0 + cw * b as f64) * 100.0).round() / 100.0,
                            y0 + ch * c as f64,
                            (cw * 100.0).round() / 100.0,
                            ch - 2.0,
                        ),
                        0.0,
                        class,
                    );
                }
            }
        }
        let yb = y0 + ch * CLASSES as f64;
        svg.text((x0, yb + 12.0), "lf-small lf-muted", "batch 1");
        svg.text((392.0, yb + 12.0), "lf-end lf-small lf-muted", "batch 64");
        let lines = [
            format!(
                "{}; buffer: {}",
                match Self::shards(self.open) {
                    None => "one sorted file".to_owned(),
                    Some(n) => format!("{n} of 64 shards open"),
                },
                counted(self.buffer(), "ticket", "tickets")
            ),
            format!("mixed batches (no class over 16): {} of 64", m.mixed),
            format!("classes in a batch: {} on average", tidy(m.classes, 2)),
            format!(
                "moved {} places on average; at most {} earlier",
                tidy(m.moved, 1),
                m.earliest
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            let class = if k == 1 {
                "lf-small lf-bold"
            } else {
                "lf-small"
            };
            svg.text((8.0, yb + 36.0 + 19.0 * k as f64), class, line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "buffer",
                "Buffer",
                (0.0, f64::from(MAX_BUF_EXP), 1.0),
                f64::from(self.exp),
                grouped(self.buffer() as u128),
            ),
            slider(
                "open",
                "Shards open",
                (0.0, f64::from(MAX_OPEN_STOP), 1.0),
                f64::from(self.open),
                Self::shards(self.open).map_or("one sorted file".to_owned(), |n| n.to_string()),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("buffer") {
            self.exp = stop(v, 0, MAX_BUF_EXP);
        }
        if let Some(v) = action.set("open") {
            self.open = stop(v, 0, MAX_OPEN_STOP);
        }
    }

    fn readout(&self) -> String {
        let m = self.run();
        format!(
            "Read as {} through a buffer of {}, {} of 64 batches are mixed, a batch holds {} classes on average, and a ticket moves {} places on average and at most {} earlier.",
            self.source(),
            counted(self.buffer(), "ticket", "tickets"),
            m.mixed,
            tidy(m.classes, 2),
            tidy(m.moved, 1),
            m.earliest,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "open" => is(want, Self::shards(self.open).map_or(0.0, |n| n as f64)),
            "buffer" => is(want, self.buffer() as f64),
            "fewest" => flag(want, self.fewest()),
            _ => false,
        })
    }
}

// DistributedSampler.

const RANK_OPTIONS: [usize; 3] = [2, 3, 4];
const MIN_N: u32 = 4;
const MAX_N: u32 = 20;

/// DistributedSampler's partition, from its v2.15.0 source, with this
/// lesson's own permutation: the indices of each rank.
pub fn partition(n: usize, ranks: usize, epoch: u64, seed: u64) -> Vec<Vec<usize>> {
    let mut idx = permuted(n, seed + epoch);
    let per = n.div_ceil(ranks);
    let total = per * ranks;
    let pad = total - n;
    let head: Vec<usize> = idx.iter().cycle().take(pad).copied().collect();
    idx.extend(head);
    (0..ranks)
        .map(|r| idx[r..total].iter().step_by(ranks).copied().collect())
        .collect()
}

/// 0..n in the order a fixed generator seeded with `seed` gives.
fn permuted(n: usize, seed: u64) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..n).collect();
    let mut rng = Rng(seed);
    for i in (1..n).rev() {
        let j = rng.below(i + 1);
        idx.swap(i, j);
    }
    idx
}

/// DistributedSampler over an epoch, with or without set_epoch.
#[derive(Clone, Debug)]
pub struct Sampler {
    n: u32,
    ranks: usize,
    /// The training loop's epoch.
    epoch: u64,
    /// The sampler's own epoch in this epoch and the last.
    seen: u64,
    last: Option<u64>,
    set_epoch: bool,
}

impl Sampler {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            n: stop(spec.number("n", 10.0), MIN_N, MAX_N),
            ranks: stop(spec.number("ranks", 1.0), 0, 2) as usize,
            epoch: 0,
            seen: 0,
            last: None,
            set_epoch: !spec.flag("forget"),
        }
    }

    fn r(&self) -> usize {
        RANK_OPTIONS[self.ranks]
    }

    fn padded(&self) -> usize {
        let n = self.n as usize;
        n.div_ceil(self.r()) * self.r() - n
    }

    fn parts(&self) -> Vec<Vec<usize>> {
        partition(self.n as usize, self.r(), self.seen, 0)
    }

    fn repeats(&self) -> bool {
        self.last == Some(self.seen)
    }
}

impl Figure for Sampler {
    fn size(&self) -> (u32, u32) {
        (400, 280)
    }

    fn draw(&self) -> String {
        let n = self.n as usize;
        let r = self.r();
        let idx = {
            let mut i = permuted(n, self.seen);
            let pad = self.padded();
            let head: Vec<usize> = i.iter().cycle().take(pad).copied().collect();
            i.extend(head);
            i
        };
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!("epoch {}: shuffled with seed 0 + {}", self.epoch, self.seen),
        );
        let cw = 16.5;
        for (k, &i) in idx.iter().enumerate() {
            let x = 8.0 + cw * k as f64;
            let class = format!("lf-c{}", k % r + 1);
            svg.rect((x, 28.0, cw - 2.0, 24.0), 2.0, &class);
            svg.text(
                (x + (cw - 2.0) / 2.0, 45.0),
                "lf-mid lf-small",
                &i.to_string(),
            );
            svg.text(
                (x + (cw - 2.0) / 2.0, 66.0),
                "lf-mid lf-tiny lf-muted",
                &format!("r{}", k % r),
            );
        }
        if self.padded() > 0 {
            let a = 8.0 + cw * n as f64;
            let b = 8.0 + cw * idx.len() as f64 - 2.0;
            svg.line((a, 74.0), (b, 74.0), "lf-line");
            svg.text((a, 88.0), "lf-small lf-warn", "padding");
        }
        let parts = self.parts();
        for (k, part) in parts.iter().enumerate() {
            let y = 116.0 + 20.0 * k as f64;
            let list: Vec<String> = part.iter().map(ToString::to_string).collect();
            svg.text((8.0, y), "lf-small lf-bold", &format!("rank {k}"));
            svg.text((64.0, y), "lf-small lf-mono", &list.join(" "));
        }
        let twice: Vec<String> = idx[n..].iter().map(ToString::to_string).collect();
        let y = 116.0 + 20.0 * parts.len() as f64 + 8.0;
        svg.text(
            (8.0, y),
            "lf-small",
            &format!(
                "{} slots for {n} samples; seen twice: {}",
                idx.len(),
                if twice.is_empty() {
                    "none".to_owned()
                } else {
                    twice.join(", ")
                }
            ),
        );
        svg.text(
            (8.0, y + 22.0),
            if self.repeats() {
                "lf-small lf-bad lf-bold"
            } else {
                "lf-small"
            },
            &if self.epoch == 0 {
                "the first epoch".to_owned()
            } else if self.repeats() {
                "set_epoch not called: the same order as last epoch".to_owned()
            } else {
                "a new order this epoch".to_owned()
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "n",
                "Samples",
                (f64::from(MIN_N), f64::from(MAX_N), 1.0),
                f64::from(self.n),
                self.n.to_string(),
            ),
            pick("ranks", "Ranks", &["2", "3", "4"], self.ranks),
            button("next", "Next epoch", true),
            toggle("set", "Call set_epoch", self.set_epoch),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("n") {
            self.n = stop(v, MIN_N, MAX_N);
        }
        if let Some(i) = action.picked("ranks") {
            self.ranks = i.min(RANK_OPTIONS.len() - 1);
        }
        match action.pressed() {
            Some("next") => {
                self.last = Some(self.seen);
                self.epoch += 1;
                if self.set_epoch {
                    self.seen = self.epoch;
                }
            }
            Some("set") => self.set_epoch = !self.set_epoch,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        format!(
            "Epoch {} with {} on {} ranks: the sampler shuffles with seed 0 + {}{}, pads to {} slots so that each rank gets {}, and {}; {}.",
            self.epoch,
            counted(self.n as usize, "sample", "samples"),
            self.r(),
            self.seen,
            if self.set_epoch {
                ""
            } else {
                " because set_epoch is not called"
            },
            self.n as usize + self.padded(),
            counted((self.n as usize).div_ceil(self.r()), "index", "indices"),
            match self.padded() {
                0 => "no sample is seen twice".to_owned(),
                p => format!("{} seen twice", counted(p, "sample is", "samples are")),
            },
            if self.repeats() {
                "the order repeats last epoch's"
            } else {
                "the order is new"
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "ranks" => is(want, self.r() as f64),
            "n" => is(want, f64::from(self.n)),
            "padded" => is(want, self.padded() as f64),
            "epoch" => is(want, self.epoch as f64),
            "repeat" => flag(want, self.repeats()),
            "set" => flag(want, self.set_epoch),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = loading();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 5);
        let figures = steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. } | Step::Do { .. }) {
                texts += 1;
                assert!(texts <= 2, "three texts in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(steps.get(i + 1), Some(Step::Question(_))), "{i}");
            }
        }
        let number = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .and_then(|q| match q.answer {
                    Answer::Number { value, .. } => Some(value),
                    _ => None,
                })
        };
        assert_eq!(number(".workers"), Some(7.0));
        assert_eq!(number(".earliest"), Some(9999.0));
        let gib = number(".inflight").unwrap();
        assert!((gib - 2.3).abs() < 1e-9, "{gib}");
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains('\u{2014}'), "an em dash");
        assert!(all.contains("Next: Data parallelism: averaging gradients."));
        assert!(!all.contains("thinkpad") && !all.contains("acer5") && !all.contains("acer7"));
    }

    #[test]
    fn the_numbers_in_the_text_hold() {
        // 3 200 tickets a second at 2 ms: 6.4 workers, so 7.
        assert!((MODEL_RATE * TICKET_MS / 1000.0 - 6.4).abs() < 1e-12);
        // One image batch is 154 140 672 bytes; 16 of them 2.297 GiB.
        assert_eq!(BATCH as f64 * IMAGE_BYTES, 154_140_672.0);
        let gib = 16.0 * 154_140_672.0 / GIB;
        assert!((gib - 2.297).abs() < 0.001, "{gib}");
        // A token batch is 1 MiB.
        assert_eq!(bytes(BATCH as f64 * 512.0 * 8.0), "1 MiB");
        // The server's shuffle output is this file's buffer.
        let sorted: Vec<usize> = (0..ITEMS).collect();
        let out = buffered(&sorted, 1024, SEED);
        let m = Shuffle::mix(None, 1024);
        assert_eq!(m.earliest, 1023);
        assert!((m.moved - 653.7).abs() < 0.05, "{}", m.moved);
        assert_eq!(m.mixed, 0);
        assert_eq!(out.len(), ITEMS);
        let full = Shuffle::mix(None, 4096);
        assert_eq!(full.mixed, 63);
        assert_eq!(full.earliest, 3998);
        assert!((Shuffle::mix(None, 256).classes - 2.94).abs() < 0.005);
        // And its sampler.
        assert_eq!(
            partition(10, 4, 0, 0),
            vec![vec![6, 8, 0], vec![3, 1, 5], vec![2, 4, 6], vec![9, 7, 3]]
        );
        assert_eq!(
            partition(10, 4, 1, 0),
            vec![vec![4, 9, 7], vec![2, 3, 5], vec![8, 0, 4], vec![1, 6, 2]]
        );
    }

    #[test]
    fn workers_feed_the_gpu_as_the_sum_says() {
        let at = |w: f64, extra: &[(&str, f64)]| {
            let mut spec = fig("dl-workers").set("workers", w);
            for (k, v) in extra {
                spec = spec.set(k, v);
            }
            Workers::new(&spec)
        };
        // In turns: about 1 ÷ (0.512 + 0.08) batches a second.
        let none = at(0.0, &[]);
        let turns = BATCH as f64 / (0.512 + 0.08);
        assert!(
            (none.current().thr - turns).abs() < 0.1 * turns,
            "{:?}",
            none.current().thr
        );
        // One worker: about 500 a second.
        let one = at(1.0, &[]).current().thr;
        assert!((one - 500.0).abs() < 60.0, "{one}");
        let seven = at(7.0, &[]);
        assert!(seven.current().idle < FED, "{:?}", seven.current().idle);
        assert!(at(6.0, &[]).current().idle > FED);
        assert!(seven.current().wait_max <= 14);
        // Prefetch 1 starves the GPU at 7.
        assert!(at(7.0, &[("prefetch", 1.0)]).current().idle > 0.05);
        // At 3 ms the cores cap it near 7 ÷ 0.768 batches a second.
        let cap = 7.0 / 0.768 * BATCH as f64;
        let best = at(16.0, &[("cost", 3.0)]).best();
        assert!((best - cap).abs() < 0.06 * cap, "{best} {cap}");
    }

    #[test]
    fn the_worker_goals_are_reachable() {
        let mut f = Workers::new(&fig("dl-workers"));
        assert!(!f.reached("cost=2&rate=3200&prefetch=2&fewest=1"));
        f.act(&set("workers", 7.0));
        assert!(f.reached("cost=2&rate=3200&prefetch=2&fewest=1"));
        f.act(&set("workers", 8.0));
        assert!(!f.reached("cost=2&rate=3200&prefetch=2&fewest=1"));
        f.act(&set("cost", 3.0));
        f.act(&set("workers", 2.0));
        let curve: Vec<_> = f.curve.iter().map(|r| r.thr.round()).collect();
        let wall = f.wall_at();
        assert!(
            (FREE_CORES..=FREE_CORES + 3).contains(&wall),
            "{wall} {curve:?}"
        );
        assert!(!f.reached("cost=3&rate=3200&prefetch=2&wall=1"));
        f.act(&set("workers", f64::from(wall)));
        assert!(f.reached("cost=3&rate=3200&prefetch=2&wall=1"), "{curve:?}");
        f.act(&set("workers", 7.0));
        let draw = f.draw();
        assert!(draw.contains("the model&#39;s rate") || draw.contains("the model's rate"));
        assert!(f.readout().contains("7 workers"));
    }

    #[test]
    fn storage_is_requests_or_the_link() {
        let files = Storage::at(0, 16, 0);
        assert_eq!(TICKETS.div_ceil(SHARDS[0]), 3_000_000);
        assert!((files.requests - 3e6 * 0.050_039_062_5 / 16.0).abs() < 1e-6);
        assert!(!files.by_link());
        assert!((Storage::at(0, 16, 3).link - 11.718_75).abs() < 1e-9);
        assert!((Storage::at(0, 16, 2).requests - 3000.0 * 0.089_062_5 / 16.0).abs() < 1e-9);
        assert!((Storage::at(0, 16, 3).requests - 300.0 * 0.440_625 / 16.0).abs() < 1e-9);
        assert!(!Storage::at(0, 16, 2).by_link());
        assert!(Storage::at(0, 16, 3).by_link());
        assert!(!Storage::at(0, 4, 3).by_link());
        let mut f = Storage::new(&fig("dl-storage").set("conns", 4));
        assert!(!f.reached("store=0&conns=16&smallest=1"));
        for shard in 1..=3 {
            f.act(&choose("shard", shard));
        }
        assert!(f.reached("store=0&conns=16&smallest=1"));
        f.act(&choose("shard", 4));
        assert!(!f.reached("store=0&conns=16&smallest=1"));
        assert!(f.draw().contains("bound by the link"));
        f.act(&choose("store", 1));
        f.act(&choose("shard", 0));
        assert!(f.readout().contains("local SSD"));
    }

    #[test]
    fn open_shards_mix_without_a_buffer() {
        // The sorted file needs the whole stream in its buffer.
        let need = (0..=MAX_BUF_EXP)
            .find(|&e| Shuffle::mix(None, 1 << e).mixed >= MIXED_GOAL)
            .unwrap();
        assert_eq!(need, MAX_BUF_EXP);
        assert_eq!(Shuffle::mix(None, 4096).mixed, SORTED_FULL_MIXED);
        // Shards, no buffer: the fewest open is the goal's.
        let fewest = (1..=MAX_OPEN_STOP)
            .find(|&s| Shuffle::mix(Shuffle::shards(s), 1).mixed >= MIXED_GOAL)
            .unwrap();
        assert_eq!(fewest, OPEN_GOAL_STOP);
        assert_eq!(Shuffle::shards(OPEN_GOAL_STOP), Some(16));
        let mut f = Shuffle::new(&fig("dl-shuffle"));
        assert!(!f.reached("buffer=1&fewest=1"));
        f.act(&set("open", f64::from(OPEN_GOAL_STOP - 1)));
        assert!(!f.reached("buffer=1&fewest=1"));
        f.act(&set("open", f64::from(OPEN_GOAL_STOP)));
        assert!(f.reached("buffer=1&fewest=1"), "{}", f.readout());
        f.act(&set("open", f64::from(OPEN_GOAL_STOP + 1)));
        assert!(!f.reached("buffer=1&fewest=1"));
        // Every ticket comes out once, and none more than k − 1 early.
        for e in 0..=MAX_BUF_EXP {
            let m = Shuffle::mix(Some(16), 1 << e);
            assert!(m.earliest < 1 << e, "{e}");
            assert_eq!(m.counts.iter().flatten().sum::<usize>(), ITEMS);
        }
        let draw = f.draw();
        assert!(draw.contains("class 8") && draw.contains("mixed batches"));
    }

    #[test]
    fn the_sampler_pads_and_repeats() {
        // Every rank gets the same count; padding is the first indices.
        for n in MIN_N as usize..=MAX_N as usize {
            for r in RANK_OPTIONS {
                let parts = partition(n, r, 3, 0);
                let per = n.div_ceil(r);
                assert!(parts.iter().all(|p| p.len() == per));
                let mut all: Vec<usize> = parts.concat();
                all.sort_unstable();
                all.dedup();
                assert_eq!(all.len(), n, "every sample is seen");
            }
        }
        let mut f = Sampler::new(&fig("dl-sampler"));
        let goal = "ranks=4&padded=3&epoch=2&repeat=1";
        assert!(!f.reached(goal));
        f.act(&set("n", 13.0));
        f.act(&choose("ranks", 2));
        f.act(&press("next"));
        f.act(&press("set"));
        f.act(&press("next"));
        assert!(f.reached(goal), "{}", f.readout());
        assert!(f.draw().contains("same order as last epoch"));
        // With set_epoch, the order changes.
        let mut g = Sampler::new(&fig("dl-sampler").set("n", 13).set("ranks", 2));
        g.act(&press("next"));
        g.act(&press("next"));
        assert!(!g.reached(goal));
        assert!(g.draw().contains("padding"));
    }
}
