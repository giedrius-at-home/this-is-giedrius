# Assignments: "Distributed training" (course id `training`)

Eight lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
argument name, default and formula yourself against a primary source
of ONE named release, which you look up and name in the lesson:

- PyTorch's documentation and source at ONE release tag (say which):
  `torch.utils.data` (DataLoader, samplers, DistributedSampler),
  `torch.nn.parallel.DistributedDataParallel` and the design note on
  DDP, `torch.distributed` (process groups, backends, `torchrun`),
  `torch.distributed.fsdp` (and FSDP2 if that release has it),
  `torch.amp` (autocast, GradScaler), `torch.profiler`,
  `torch.save` and `state_dict`, the notes on reproducibility and on
  CUDA semantics;
- DeepSpeed's documentation at a named release and the ZeRO paper
  (Rajbhandari and others, SC 2020) for what each stage partitions;
- NVIDIA's NCCL documentation for what the library does, and its
  release notes for algorithms; Horovod's paper (Sergeev and Del
  Balso, 2018) and Patarasuk and Yuan (2009) for ring all-reduce and
  its optimality; Goyal and others (2017) for the linear scaling rule
  and warm-up; Li and others (VLDB 2020) for the DDP design;
- Slurm's documentation at a named version for signals, grace time,
  pre-emption and requeue; the system pages of SURF (Snellius), LUMI
  and JUPITER for what GPU nodes and interconnects those machines
  have, dated. Do not recall a node's GPU count or a link's speed.

Where an outline and a source disagree, the source wins; say so in
your report. Speed-ups, throughputs and time shares on GPUs are
exactly what must not come from memory: a number is quoted with its
source, hardware and date, or it comes from a figure's model with the
assumptions stated, or it is absent.

He has trained models with PyTorch on one GPU or on Databricks
without looking inside the loop. Lean, by id and without re-teaching,
on: `parallel.messages`, `parallel.collectives` (broadcast and
reduction trees: this course takes the all-reduce from there),
`parallel.scaling` (strong and weak scaling, Karp-Flatt),
`performance.scaling`, `performance.precision` and the first course's
lesson on floats (read `crates/learn-content/src/bits/mod.rs` for its
real id), `formats` and `streaming` for data on disk, `serving` for
the other half of a model's life. The course "GPUs" sits before this
one in the map and is written after it: you may say "the GPU course
shows the hardware" and no more. After this course he can read a
profile of a training step and name its bottleneck, size a data
loader, explain exactly what is averaged when and why two GPUs do not
double the speed, compute an all-reduce's time on a ring and a tree,
say what DDP, FSDP and DeepSpeed's ZeRO each keep on every GPU,
resume a run bit for bit after a pre-emption, use mixed precision and
gradient accumulation without changing what is computed more than he
means to, and find the wall in a scaling curve.

## What can be run on this machine, and what cannot

Here: Rust 1.99.1 with the standard library, Python 3 with its
standard library (no NumPy, no PyTorch), 2 shared cores, no GPU.
Nothing may be installed.

- CAN run: a small model with hand-written backpropagation in plain
  Rust or Python (a linear model or a two-layer perceptron on seeded
  data), gradient averaging among threads or processes over channels
  or 127.0.0.1 sockets, all-reduce by ring and by tree with message
  and byte counts, checkpoint and restart of that loop, the arithmetic
  of half precision done with integer bit operations, simulations of a
  data loader's queue. Show real output; timings are "about, on two
  shared cores" and prove nothing about GPUs.
- CANNOT run (flag NOT RUN; write from the named release's
  documentation; give the learner's commands): every line of PyTorch,
  `torchrun`, NCCL, DeepSpeed, Slurm, `nvidia-smi`. His two Acer
  laptops have one Nvidia GPU each: DDP with two processes on one GPU
  is possible but shows no speed-up, and DDP across the two laptops
  over his home network is possible and slow: say both plainly, give
  the commands (`python -m venv`, the `pip install torch` line for
  his platform taken from pytorch.org's selector, `torchrun
  --nproc_per_node=2 train.py`, and the multi-node form with the
  rendezvous address), and say what he should look at, without
  inventing output. On the Mac: PyTorch on CPU or MPS runs DDP on CPU
  only; say so if the documentation does.

Files are `crates/learn-content/src/training/<file>.rs`; lesson ids
are `training.<name>` (`Lesson::new("training", "<name>", ...)`).

The running example is a model that classifies the free-text reason
of a help-desk ticket, trained on a few million examples: small
enough to reason about, with numbers that are the example's choices.
For scale, a second example where needed: fine-tuning a language
model of a few billion parameters on a node with several GPUs of a
named European machine (the node's facts from its page).

## 1. step.rs · `training.step` · prefix `step-` · "Where the time goes in a training step"

Cover: one step, in order: fetch a batch (storage, decode, augment,
collate), move it to the device, forward, loss, backward, optimiser
step, and now and then logging, evaluation and a checkpoint; which of
these run on the CPU, which on the GPU, and which wait for each
other; the time line of one step and of an epoch; GPU operations are
asynchronous (a call returns before the kernel finishes), so timing
with a wall clock around a line measures the wrong thing unless you
synchronise (`torch.cuda.synchronize`), FROM THE DOCUMENTATION;
throughput in samples a second and the two ceilings: what the loader
can supply and what the model can consume; the step runs at the
smaller: the bottleneck (lean on `streaming`'s backpressure if it
fits); how to find it without a profiler: run the model on one cached
batch (the model's ceiling), run the loader alone (its ceiling), and
compare with the real loop; GPU utilisation from `nvidia-smi` and
what that percentage means EXACTLY as NVIDIA documents it (the share
of the sample period in which a kernel was running, not how much of
the GPU was used); the profiler: `torch.profiler` with its
activities, `schedule`, `record_function` and the table sorted by CUDA
time, from the documentation; memory in a step: parameters,
gradients, optimiser state (Adam keeps two more values a parameter:
compute the bytes for a stated model) and activations kept for the
backward pass, which grow with the batch; the batch size as the
lever: larger batches use the device better until memory ends or the
loader starves; the first step being slow (warm-up, cuDNN's
autotuner, compilation) and why to discard it (lean on
`performance.measuring`); Amdahl applied to a step: the share that is
not the model bounds what more GPUs can buy (the tie to the last
lesson of the course).
Run here: a training loop for a two-layer perceptron in plain Rust or
Python with every phase timed (`Instant`), printing the share of each
phase, then again with an artificial slow loader: real output, marked
as a CPU toy that shows the method and not the numbers of a GPU.
Figures, for example: `step-timeline` (phases of a step with
durations he sets and a toggle for asynchronous execution: what a
naive timer attributes to each line against the truth; goals: a
set-up in which the naive timer blames `loss.item()` for the forward
pass; the true share of the loader); `step-bottleneck` (loader
samples a second and model samples a second as sliders, with batch
size: throughput, GPU utilisation by the documented definition, and
the queue between them; goals: 100 percent utilisation with a
starving loader explained, if the model allows it; the loader rate
needed for a stated throughput); `step-memory` (parameters, optimiser,
batch size and activation bytes a sample: memory in use against a
stated GPU; goals: the largest batch that fits; what Adam adds over
SGD); `step-amdahl` (shares of a step that scale with GPUs and that
do not: the speed-up at 2, 4, 8 GPUs by the model; goal: the share of
loading at which 8 GPUs give under 4 times).
Calculations: samples a second from step time and batch; the share of
each phase from stated times; optimiser bytes for stated parameters;
the largest batch for stated memory; the speed-up bound from a stated
serial share.
Next: the phase that is most often the slow one.

## 2. loading.rs · `training.loading` · prefix `dl-` · "Data loading as the usual bottleneck"

Cover: why loading is slow: it is CPU work (decoding, tokenising,
augmenting) and I/O, done in Python; PyTorch's DataLoader FROM THE
DOCUMENTATION AND SOURCE AT THE NAMED RELEASE: map-style against
iterable datasets, the sampler and batch sampler, `collate_fn`,
`num_workers` (worker processes, not threads, because of the GIL:
say what the release's documentation says, and what free-threaded
Python changes only if the documentation says so), how an index
travels to a worker and a batch travels back (queues, pickling,
shared memory for tensors), `prefetch_factor` and its default, so
batches in flight = workers × prefetch factor, `persistent_workers`,
`pin_memory` (page-locked host memory so that the copy to the GPU can
be asynchronous with `non_blocking=True`: the GPU course's lesson on
transfers has the mechanism), `drop_last`, the worker start method
and what fork copies (lean on `linux.processes` by its real id); the
arithmetic: workers needed = model samples a second × CPU seconds a
sample, against the cores he has; memory of the prefetch queue;
random access against sequential reads: a map-style dataset of small
files on object storage or a network file system pays a request a
sample (lean on `formats.storage`), sharded sequential formats
(WebDataset tar shards, TFRecord, Parquet row groups: lean on
`formats`) read in order with a shuffle buffer: what a shuffle buffer
of size k does and does not randomise; the page cache makes the
second epoch fast and the benchmark wrong (lean on `linux.memory` by
its real id); a parallel file system and its metadata server as the
cluster's version of the small-files problem, with the advice a named
centre gives (SURF's or LUMI's documentation on many small files and
local scratch: cite the page); decoding on the GPU (NVIDIA DALI) by
name; caching decoded tensors against the storage it costs; the
distributed case: each rank must see a different share of the data:
`DistributedSampler` (how it partitions and pads so that every rank
gets the same count, `set_epoch` and what happens if he forgets it:
from the source), and workers × ranks processes on one node;
reproducibility: seeds per worker (`worker_init_fn`, `generator`),
from the reproducibility note; the same problem in his own field: a
Spark job that feeds training, Petastorm or a Delta table read with
a loader, by name where the tie is real.
Run here: a simulation in Rust or Python of workers filling a bounded
queue that a consumer drains at a stated rate: throughput against
workers, and the queue's occupancy; a shuffle buffer over a sorted
stream with a measure of how far items move; the partition a
distributed sampler makes for stated n, ranks and epoch seed,
re-implemented from the source and labelled as such. Real output.
Figures, for example: `dl-workers` (CPU seconds a sample, workers,
prefetch factor and the model's rate: throughput, idle GPU share and
batches in memory, by a stepped simulation; goals: the fewest workers
that keep the model fed; the setting where more workers stop
helping); `dl-shuffle` (a stream sorted by class through a shuffle
buffer of size k: the class mix of each batch; goals: the smallest
buffer under a stated imbalance; shards read in random order with a
small buffer doing as well); `dl-storage` (files a sample against
shards, a latency a request and a bandwidth: seconds an epoch of the
example, as a model; goal: the shard size at which the epoch is
bound by bandwidth and not by requests); `dl-sampler` (n samples, R
ranks, epoch: which indices each rank gets, with the padding marked
and `set_epoch` on or off; goals: an n where two ranks see one sample
twice; show that forgetting `set_epoch` repeats the order).
Calculations: workers for a stated model rate and decode cost;
batches and bytes held in flight; requests an epoch for files against
shards; samples a rank after padding; the expected displacement a
buffer allows.
Next: more than one GPU, and what they must agree on.

## 3. averaging.rs · `training.averaging` · prefix `grad-` · "Data parallelism: averaging gradients"

Cover: the idea: R replicas of the model, each computes the gradient
of its own share of a batch, the gradients are averaged, and every
replica applies the same update; the algebra: the mean of the
per-shard mean gradients equals the gradient of the whole batch when
the shards are equal in size (show it, and what unequal shards do),
so synchronous data-parallel SGD with R replicas and per-replica
batch b computes exactly the step of one process with batch R·b, up
to floating-point order (lean on `performance.precision`); therefore
the "speed-up" is weak scaling of the batch, not the same training
done faster: the effective batch grew, and optimisation changes: the
linear scaling rule and warm-up FROM GOYAL AND OTHERS (what they
claim, for which models, and its limits), and the alternative of
keeping the global batch and giving each replica b/R; what must be
identical across replicas: the initial weights (one seed or a
broadcast), the update (so the optimiser state), and what must
differ: the data (the sampler of lesson 2) and the augmentation
seeds; batch normalisation as the layer that breaks the algebra
(statistics per replica; SyncBatchNorm, from the documentation);
synchronous against asynchronous: a parameter server with stale
gradients (Hogwild and Downpour SGD by name with their papers) and
why synchronous all-reduce won on GPUs; the slowest replica sets the
pace (stragglers: lean on `dataflow`); how DDP does it, FROM THE
DESIGN NOTE AND THE VLDB PAPER: one process a GPU, gradients
all-reduced in buckets as the backward pass produces them (so
communication overlaps with computation), `bucket_cap_mb` and its
default, parameters must be used in the forward pass
(`find_unused_parameters`), the loss is local and only gradients are
shared, metrics must be reduced by him; `nn.DataParallel` as the old
single-process way and why the documentation advises against it;
what limits the speed-up: the all-reduce (next lesson), the loader
shared by more processes, and everything in a step that does not
shrink.
Run here: a linear or two-layer model in plain Rust or Python on
seeded data: one process with batch 4b against four replicas with
batch b averaging their gradients: the weights after ten steps
compared (equal to within floating-point reordering: print the
largest difference, and make it exactly equal by fixing the order of
summation if you can show how); the same with unequal shards, wrong
unless weighted. Real output.
Figures, for example: `grad-average` (four replicas with small
gradient vectors from shards he sizes: the plain mean against the
weighted mean against the whole-batch gradient; goals: shards where
the plain mean is wrong; make it right two ways); `grad-batch`
(replicas and per-replica batch against the global batch, the steps
an epoch and the learning rate by the linear rule with warm-up, as
the paper states it; goals: the learning rate for 8 replicas from a
stated base; the configuration that keeps the single-GPU training
exactly); `grad-sync` (replicas with step times he sets, synchronous
against asynchronous with stale gradients on a small quadratic
problem the model really optimises: time a step and the loss curve;
goals: the straggler's cost; a staleness at which the asynchronous
run diverges); `grad-buckets` (a backward pass producing gradients
layer by layer and an all-reduce a bucket: the overlap on a time
line against one all-reduce at the end, as a model; goal: the bucket
size with the shortest step under stated costs).
Calculations: the mean of means against the whole-batch mean for
stated numbers; the global batch and the scaled learning rate; steps
an epoch; step time with a stated straggler; bytes of gradient a step
for a stated model.
Next: how those gradients are averaged across machines.

## 4. allreduce.rs · `training.allreduce` · prefix `ring-` · "All-reduce and the network under it"

Cover: the operation: every one of R ranks holds a vector of n bytes
and all must end with the sum (the mean follows): `MPI_Allreduce` of
`parallel.collectives`, now with n in gigabytes; the cost model t = α
+ β·n of `parallel.messages`; the algorithms with their costs under
that model, each derived: (a) through one rank (a parameter server or
reduce-then-broadcast): 2(R−1) messages of size n through one link,
(b) a binomial tree: 2·⌈log2 R⌉ rounds, each moving n, (c) the ring
all-reduce in two phases over R−1 steps each (scatter-reduce then
all-gather), each step moving n/R: every rank sends 2(R−1)·n/R bytes
in total, which approaches 2n whatever R is, and that this is optimal
in bandwidth FROM PATARASUK AND YUAN; so the ring wins for large
vectors and few ranks, the tree for many ranks or small vectors
(latency term 2(R−1)·α against 2·log2 R·α): find the crossover; what
real libraries do: NCCL (what its documentation says about rings and
trees and how it chooses; do not state a threshold you did not read),
MPI implementations choosing by size (from `parallel.collectives`);
the network under it: inside one node the GPUs are joined by
NVLink or PCIe, between nodes by InfiniBand or Ethernet with RDMA:
for ONE named European machine give the GPU node's links from its
own page, dated; bandwidth against the gradient's size: seconds a
step for a stated model at stated link speeds, as arithmetic and not
as a measurement; why a home network between his two laptops makes
the all-reduce the whole step: compute it for 1 Gbit/s; reducing the
bytes: half-precision gradients, gradient compression and
sparsification by name with a paper each, accumulating several steps
before a reduction (the tie to lesson 7), and why overlap with the
backward pass (lesson 3's buckets) hides part of it; topology
matters: a ring laid over a fat tree, by name; GPU-aware MPI and
NCCL's transports by name; failure: one rank that dies stalls the
all-reduce and the job, so the whole job restarts from a checkpoint
(lesson 6): the contrast with a Spark job that retries a task (lean
on `dataflow.faults` by its real id).
Run here: ring and tree all-reduce among R = 4 and 8 threads over
channels in plain Rust, on vectors of stated length, counting
messages and bytes a rank and checking that every rank ends with the
same sum; the counts beside the formulas. Real output. No timings
that claim anything about a network.
Figures, for example: `ring-steps` (R ranks in a ring, each with a
vector cut in R chunks: he steps scatter-reduce and all-gather and
sees every chunk's partial sum; goals: all ranks complete at R = 4;
the bytes sent by one rank predicted for R = 8); `ring-tree` (the
same reduction by tree and through one rank: rounds, bytes on the
busiest link; goal: the algorithm with the least load on any one
link); `ring-cost` (R, n, α and β as sliders, the three formulas
plotted, labelled a model; goals: the R at which the tree overtakes
the ring for a stated small vector; the vector size at which the ring
wins at R = 64); `ring-link` (a model's parameters and precision, a
link speed chosen from named kinds with their rates as the figure's
stated choices, and the step's compute time: the share of a step
spent in the all-reduce; goal: the link at which it falls under 10
percent).
Calculations: bytes sent a rank by the ring for stated n and R;
rounds and time of the three algorithms under stated α and β; the
crossover R; seconds to all-reduce a stated model's gradients at a
stated link speed; the speed-up bound it implies (the tie to
`parallel.scaling`).
Next: what to do when the model does not fit one GPU.

## 5. splits.rs · `training.splits` · prefix `split-` · "DDP, FSDP and DeepSpeed: what each splits"

Cover: the memory of training, per parameter: the weight, the
gradient, the optimiser state (for Adam two more), in which
precision each (the accounting of the ZeRO paper for mixed precision:
quote its bytes a parameter and say it is the paper's), plus
activations; DDP replicates all of it on every GPU: it splits the
DATA and nothing else, so a model that does not fit one GPU does not
fit eight; ZeRO, FROM THE PAPER: stage 1 partitions the optimiser
state across ranks, stage 2 also the gradients, stage 3 also the
parameters themselves, with the memory a rank of each as formulas in
R and the communication each adds (stage 3 gathers a layer's
parameters before using it and frees them after); PyTorch's FSDP as
the same idea as stage 3 FROM ITS DOCUMENTATION AT THE NAMED RELEASE
(what a unit of sharding is, all-gather before forward and backward,
reduce-scatter of gradients, the sharding strategies by their real
names, and FSDP2 if the release has it and how its API differs);
DeepSpeed as the library that ships ZeRO (its configuration keys for
the stage and for offload, from its documentation); the cost: stage 3
and FSDP send every parameter over the network once or twice a step,
on top of the gradients: bytes a step against DDP's, by the formulas;
so the choice: DDP when the model fits (fastest), ZeRO-1 or 2 when
the optimiser state is what does not fit, FSDP or ZeRO-3 when the
parameters do not; offloading to CPU memory or NVMe by name with what
it costs; the other ways to split, named and placed honestly so that
he knows the map: tensor parallelism (a layer's matrices split across
GPUs: Megatron-LM, with its paper), pipeline parallelism (layers on
different GPUs, with micro-batches and the bubble: GPipe), sequence
or context parallelism by name; and what is not splitting but saves
memory: gradient checkpointing (recompute activations: its cost as
one more forward pass, from the documentation of
`torch.utils.checkpoint`), mixed precision and accumulation (lesson
7), low-rank adapters by name; which libraries wrap these (Hugging
Face Accelerate, Lightning's strategies) in one paragraph with the
names of the options at a named release only if you read them.
Run here: nothing of PyTorch. A small program in Rust or Python that
evaluates the memory formulas for a stated model and R = 1, 2, 4, 8
for DDP and the three stages, and the bytes moved a step; and a
thread-and-channel toy of reduce-scatter and all-gather on a vector
(each rank keeps only its shard between steps, and the full vector is
assembled only while used), with the peak bytes a rank printed. Real
output.
Figures, for example: `split-memory` (parameters, precision, Adam or
SGD, ranks and the scheme: stacked bars of weights, gradients and
optimiser state a GPU by the paper's accounting, against a stated
GPU; goals: the cheapest scheme under which a stated model fits 8
GPUs of a stated size; the scheme that gains nothing at R = 1);
`split-step` (one training step under DDP against FSDP as a sequence
he steps: all-gather a layer, forward, free, and back with
reduce-scatter: the bytes resident and the bytes sent at each moment;
goals: the peak memory of a rank predicted; the layer at which the
peak occurs); `split-traffic` (bytes over the network a step for each
scheme against R, by the formulas, with a link speed: seconds a step
of communication as a model; goal: the link at which FSDP costs under
a stated share); `split-map` (a model drawn as layers and matrices;
he chooses data, tensor or pipeline parallelism: what each GPU holds
and what crosses between them a step; goals: match three stated
situations to the scheme that suits each).
Calculations: bytes a parameter under the paper's accounting; memory
a rank for each stage at stated R; whether a stated model fits; bytes
sent a step by DDP and by stage 3; the cost of gradient checkpointing
in forward passes.
Next: surviving the machine being taken away.

## 6. checkpoints.rs · `training.checkpoints` · prefix `save-` · "Checkpoints, restarts and preemption"

Cover: why: jobs on a cluster have a time limit (a named partition's
limit at SURF or LUMI, from its page), nodes fail, and cheap capacity
is pre-emptible; the failure arithmetic: with a mean time between
failures M a node and N nodes the job's is M/N; what a checkpoint
must hold to resume EXACTLY: model weights, optimiser state (momenta
and step counts), the learning-rate scheduler, the gradient scaler of
mixed precision, the epoch and step, the random number generators
(Python, NumPy, PyTorch on CPU and on each device), and the position
in the data (the sampler's epoch and offset, or the shard and
offset): go through the list with what goes wrong when each is left
out (a restart that silently replays or skips data; a learning rate
that jumps); `state_dict`, `torch.save` and `torch.load` with
`weights_only` and its default at the named release and why (pickle
executes code), safetensors by name; in DDP: save from rank 0 only,
the `module.` prefix, `map_location` on load, every rank loads then
continues; how often: the cost of writing against the work lost:
Young's formula for the interval, √(2·C·M) (Young 1974; Daly's
refinement by name), derived in outline and computed for the example;
writing safely: write to a temporary name, fsync, rename (lean on
`linux.files` and `formats.storage` by their real ids: rename is
atomic on a POSIX file system and is not a thing on an object store),
keep the last k, verify on load; size and time: bytes = parameters ×
bytes × (1 + optimiser's share), seconds at a stated file system
rate, and the parallel file system's bandwidth shared with everyone;
asynchronous and sharded checkpoints by name; pre-emption on Slurm
FROM ITS DOCUMENTATION AT THE NAMED VERSION: the signal sent at the
time limit and at pre-emption, `--signal` to be told earlier,
`KillWait`, the grace time, `--requeue` and `SLURM_RESTART_COUNT`,
and that a batch script must forward the signal to the Python process
(how: `exec` or `trap`, with the exact behaviour from the
documentation); the handler's job: set a flag, finish the step, save,
exit with a status that asks for requeue; spot instances at cloud
providers with their notice time only with a citation; elastic
training by name (`torchrun`'s restarts, from its documentation: what
`--max-restarts` does and that all workers restart); bitwise
reproducibility and its limits FROM PYTORCH'S REPRODUCIBILITY NOTE
(nondeterministic kernels, `torch.use_deterministic_algorithms`,
cuDNN benchmark mode); idempotent logging and evaluation on restart
(lean on the streaming course's exactly-once lesson by its real id
if the tie is real); the Kubernetes side by name (the course
"Schedulers").
Run here: the toy training loop of lesson 3 with a checkpoint written
atomically every k steps; killed by its own parent with SIGTERM at a
step (the child's pid captured at launch), restarted, and the final
weights compared with an uninterrupted run: bit for bit when all
state is saved, different when the generator's state or the data
position is left out. A handler that saves on SIGTERM. Real output.
All Slurm commands: NOT RUN.
Figures, for example: `save-resume` (a run with its state as a list
of items he includes or leaves out of the checkpoint; it is
interrupted where he chooses and resumed: the loss curve and the data
order against the uninterrupted run, by a real small model in the
figure; goals: an exact resume; a resume that trains on some samples
twice with no error); `save-interval` (checkpoint cost, mean time
between failures and run length: wasted time against the interval,
the simulation beside Young's formula; goals: the interval within 10
percent of the optimum; the nodes at which a stated job no longer
finishes without checkpoints); `save-signal` (a time line of a Slurm
job at its limit: the signal, the grace time, the handler's steps and
the write's duration he sets; goals: a save that completes inside the
grace time; the latest moment `--signal` may be set for a stated
write); `save-atomic` (a write of a checkpoint in steps with a crash
he places: what is on disk afterwards for overwrite in place against
write-then-rename; goal: a crash that leaves no usable checkpoint).
Calculations: the job's mean time between failures; Young's interval
for stated values; checkpoint bytes and seconds; work lost for a
stated interval and failure; the time a handler has.
Next: using less memory and fewer bits per step.

## 7. precision.rs · `training.precision` · prefix `amp-` · "Mixed precision and gradient accumulation"

Cover: half precision in bits (sign, 5 exponent, 10 fraction: lean on
the first course's float lesson by its real id): largest value,
smallest normal and subnormal, and the spacing near 1 and near 2 048,
each computed; bfloat16 (8 exponent bits, 7 fraction): the range of
single precision with fewer digits; what training in half precision
breaks: gradients under the smallest representable value become zero
(underflow), sums of many small updates into a large weight are lost
(the update smaller than half the spacing: compute a case), and
overflow in a loss or a softmax; mixed precision as the answer, FROM
PYTORCH'S DOCUMENTATION AT THE NAMED RELEASE: `torch.autocast` runs
chosen operations in half precision and keeps others in single (which
kinds, from the documented lists), the weights and the optimiser stay
in single precision, and `GradScaler` multiplies the loss by a scale
so that gradients do not underflow, unscales before the step, skips
the step if it finds infinities or NaNs and lowers the scale,
otherwise grows it (the growth factor, back-off factor and growth
interval with their defaults from the source); the canonical loop
written out; bfloat16 needing no scaler and why; what it buys: half
the bytes for activations (so a larger batch), and faster matrix
products on hardware with units for it (the GPU course's lesson on
tensor cores: name it and state no speed); what it does not change:
the weights' and optimiser's memory; checking it worked (the loss
curve against a single-precision run; NaNs); gradient accumulation:
call backward on k small batches before one optimiser step: the
gradient is the sum, so divide the loss by k to get the mean, and it
equals one batch of k·b exactly for layers without batch statistics
(batch normalisation again) up to floating point; what it costs (k
forward and backward passes a step, no memory saved in the weights)
and what it buys (an effective batch that does not fit); with DDP:
the all-reduce may be skipped on the accumulating passes
(`no_sync`, from the documentation); the scheduler and the
checkpoint must count optimiser steps, not batches; gradient clipping
with a scaler (unscale first: the documented order); the tie to the
serving course's quantisation lesson (inference at 8 or 4 bits is a
different thing: say why in two sentences).
Run here: half precision implemented with integer bit operations in
Rust or Python (Python's `struct` format `e` packs IEEE half
precision: use it) to show the spacing, an update that is lost, an
underflowing gradient and the same rescued by a scale of 65 536;
accumulation on the toy model of lesson 3: k = 4 batches of b against
one of 4b, weights compared. Real output.
Figures, for example: `amp-grid` (a number line of half-precision
values around a weight he sets and an update he sizes: is the update
kept, rounded or lost, in half, bfloat16 and single; goals: an update
lost in half and kept in single; the largest weight at which a
stated update survives); `amp-scaler` (gradients across layers with
magnitudes he shapes, and the scale: which underflow, which overflow,
and the scaler's own rule stepping the scale over iterations as the
source defines it; goals: a scale at which every gradient is
representable; watch the scaler recover from an infinity);
`amp-accumulate` (k, b and memory an activation: effective batch,
peak memory and passes a step; with a toggle for dividing the loss;
goals: the effective batch of a stated target within a stated memory;
the bug of an undivided loss seen as a k-fold learning rate);
`amp-memory` (the bars of lesson 5 with precision applied where
autocast applies it: what shrinks and what does not; goal: the
largest batch gained on a stated GPU).
Calculations: the spacing of half precision at a stated magnitude;
whether a stated update survives; the smallest gradient before and
after scaling; effective batch and optimiser steps an epoch under
accumulation; memory saved in activations.
Next: putting the course together on one curve.

## 8. wall.rs · `training.wall` · prefix `wall-` · "Reading a scaling curve and finding the wall"

Cover: the experiment of `parallel.scaling` applied to training, and
what is different: the unit is samples a second (or tokens), the
weak-scaling form is the natural one (lesson 3), and the result that
matters is time to a target quality, which throughput alone does not
give (a larger global batch may need more epochs: say what Goyal and
others found and its limits); the throughput curve over 1, 2, 4, 8
GPUs and the efficiency; the walls and how each shows itself, with
the experiment that confirms it: (1) the loader (lesson 2):
throughput flat while GPU utilisation falls; test with a cached batch;
(2) the all-reduce (lesson 4): efficiency falling with R and with
slower links, step time growing while forward and backward stay
constant in the profile; test by changing the bucket size or the
link, or by timing a run that skips the reduction; (3) the CPU cores
shared by R processes and their workers; (4) memory bandwidth and
PCIe on the host for transfers; (5) stragglers and thermal throttling
(on laptops in particular: his); (6) the serial rest of the step
(logging, evaluation on rank 0, checkpoints: lesson 6); (7) batch
normalisation synchronisation; decomposing step time from the
profiler into data, forward, backward, communication and optimiser
and fitting the model t(R) = t_compute + t_comm(R) + t_data(R);
Karp-Flatt on the throughput numbers; cost: GPU-hours to the target =
R × time, the efficiency below which more GPUs cost more than they
save in his time, and energy by name; what published scaling results
report and what to ask of them (the MLPerf Training rules as the
example of a defined benchmark: time to a quality target, from its
own documentation); a reporting checklist for his own results
(hardware, links, software releases, batch a GPU and global, learning
rate rule, precision, the data pipeline, warm-up discarded,
repetitions); and the honest statement for his own machines: two
laptops joined by a home network will show wall (2) at once, and that
is the lesson, not a failure.
Run here: the toy data-parallel training of lesson 3 over threads at
R = 1 and 2 with an artificial delay a byte in the all-reduce, at
three delays: step-time decomposition and "throughput" as a table
labelled a toy on two shared cores with a simulated link; the
Karp-Flatt arithmetic on a stated table.
Figures, for example: `wall-curve` (compute time, loader capacity,
gradient bytes, link speed and a serial share as controls: throughput
and efficiency against GPUs by the model, labelled a model, with the
binding wall named at each R; goals: a configuration whose wall is
the loader at 4 GPUs; one that scales at 90 percent to 8);
`wall-diagnose` (three stated profiles of a step at 1 and 8 GPUs: he
picks the wall and the experiment that would confirm it; goal: all
three right); `wall-target` (throughput scaling and an epochs-to-
target curve against global batch, the latter with its shape stated
as the model's assumption: time and GPU-hours to the target against
R; goals: the R with the least time; the R with the least cost);
`wall-fit` (points he picks from stated runs: fit of t_compute and
t_comm, the prediction at 16 GPUs and the Karp-Flatt fraction; goal:
predict a stated point within 10 percent).
Calculations: efficiency from stated throughputs; the communication
share from a decomposition; Karp-Flatt for each row; GPU-hours to a
target at two sizes; the predicted throughput at 16 GPUs from a
fitted model.
Next: the lab.

## Lab. lab.rs · `training.lab` · "Average gradients by hand, then let DDP do it"

(Follow `brief-lab-data.md`.) Material: `learn/labs/training/`, a
crate outside the workspace with no dependencies (std only), Python
scripts for part two, and a README.

Part one, plain Rust, every command run here by you (2 cores) with
real output, machine-specific parts neutralised: (1) `step`: the toy
training loop with each phase timed; he predicts the largest share,
then slows the loader with a flag and sees the bottleneck move;
(2) `loader`: workers and a bounded queue; he computes the workers
needed for a stated rate and checks it; (3) `average`: one process
with batch 4b against four ranks with batch b over sockets on
127.0.0.1; the largest difference in the weights; then unequal shards
with and without weighting; (4) `allreduce ring` and `allreduce
tree`: messages and bytes a rank counted against the formulas he
computes first; (5) a simulated link (`--delay-per-mb`): the share of
a step spent communicating at three settings, and the speed-up it
allows; (6) `resume`: train, interrupt with Ctrl-C (the program
saves on the signal), restart, compare with an uninterrupted run;
then with `--forget-rng` and see it diverge; (7) `half`: the lost
update and the scale that rescues an underflowing gradient.

Part two, on his own machines, NOT RUN here (no PyTorch): written
from the documentation of the named release, no output shown that was
not seen: (8) on an Acer: a virtual environment, PyTorch installed
with the line from pytorch.org for his CUDA version, `nvidia-smi` to
see the GPU; the given `train.py` (a small model on synthetic data,
single process) with the profiler's table: find the loader's share,
then change `num_workers`; (9) the given `train_ddp.py` under
`torchrun --nproc_per_node=2` on one GPU: it works and is not faster:
say why before running; check that the two ranks hold equal weights
after a step; (10) across the two Acers on the home network: the
`torchrun` commands for two nodes from the documentation, what must
be true first (same versions, reachable ports, the same script and
data on both), and the step-time decomposition: he predicts the
all-reduce's share from his link speed and the model's size by lesson
4's arithmetic; (11) mixed precision on and off with `torch.autocast`
and `GradScaler`: memory from `torch.cuda.max_memory_allocated` and
step time, and gradient accumulation to reach a batch that did not
fit; (12) optional: kill and resume the DDP run. Say in a text step
which parts were run when the lab was written and which were not.
Next: the build.

## Build. build.rs · "Data-parallel training, by hand and then with DDP"

(Follow `brief-build-data.md`.) Starter `learn/builds/grad-average/`,
reference `learn/builds/.reference/grad-average/`, build id `ddp`.
Rust, standard library only, no `unsafe`, for the part that is
graded by tests; a short Python and PyTorch part for his laptops that
no test here runs. The starter GIVES a small model with hand-written
backpropagation (a two-layer perceptron in `f32` over flat `Vec`s,
with a tested gradient check against finite differences), a seeded
generator and a synthetic data set: the model is not the subject.
About seven milestones:
1. the training loop: mini-batches from a seeded sampler, SGD with
   momentum, the loss falling on the synthetic task; tests fix the
   weights after k steps for a seed;
2. sharding the data: a distributed sampler (a different, equal share
   a rank, padded, reshuffled by epoch) as lesson 2 describes; pure
   functions with tests on many n and R;
3. gradient averaging in one process: R replicas as plain structs,
   each computing its shard's gradient, averaged (weighted when shards
   differ), one update applied to all; equal to the single-replica
   run with the R-fold batch under a fixed summation order that the
   lib documents;
4. all-reduce over a transport: ring (scatter-reduce and all-gather
   on chunks) and binomial tree, over a trait with in-memory channels
   (given, with counters) and TCP on 127.0.0.1; tests assert every
   rank's result, and the exact messages and bytes a rank;
5. the distributed trainer: R ranks as threads or processes, each
   with its replica and shard, gradients all-reduced every step,
   weights identical on all ranks after every step and equal to
   milestone 3's;
6. checkpoint and exact resume: all state of lesson 6 in one file
   written atomically; a run interrupted at any step and resumed
   equals an uninterrupted one bit for bit; a corrupt or half-written
   file is refused with a typed error;
7. gradient accumulation and a half-precision gradient exchange with
   a loss scale (conversion functions given), with tests of the
   equivalences lesson 7 states and of the underflow the scale
   prevents;
then, untested here and marked so in the README and the page: the
same model in PyTorch (`train_ddp.py`, given as a skeleton with the
DDP lines for him to fill from the documentation of the named
release), run under `torchrun` on his laptops, with a scaling table
and a profile for the write-up.
Tests are deterministic and do not depend on timing. Measures (he
predicts first): bytes a rank a step for ring against tree at R = 2,
4, 8 from his counters against the formulas; step time against a
simulated link delay and the speed-up it allows; and on his own
machines only: DDP throughput at 1 and 2 processes with the
profiler's decomposition, never quoted from this server.
