//! What each lesson stands on and what it carries: the lessons that come
//! before it (in its own course or another) and the ideas it teaches, by
//! name. The route's rules and the tutor's list of gaps read this; the
//! lessons themselves do not change.
//!
//! A lesson with no line here is safe: it stands on the lesson before it
//! in its course and names no ideas. So a new lesson works before anyone
//! has written its line.

use crate::map;

/// One lesson's line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub lesson: String,
    /// The ideas it carries, by name.
    pub concepts: Vec<&'static str>,
    /// The lessons to have finished first.
    pub requires: Vec<String>,
}

type Line = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

/// `(lesson, ideas, the lessons before it)`.
const LINES: &[Line] = &[
    // How bits move.
    (
        "bits.binary",
        &["binary numbers", "bits needed for a value"],
        &[],
    ),
    (
        "bits.bytes",
        &["hexadecimal", "bytes in memory", "byte order"],
        &["bits.binary"],
    ),
    (
        "bits.signed",
        &["two's complement", "integer overflow"],
        &["bits.bytes"],
    ),
    (
        "bits.floats",
        &["floating-point format", "rounding and precision"],
        &["bits.signed"],
    ),
    (
        "bits.gates",
        &["logic gates", "gate delay"],
        &["bits.binary"],
    ),
    (
        "bits.adder",
        &["adders and carries", "condition flags"],
        &["bits.gates", "bits.signed"],
    ),
    (
        "bits.memory",
        &["latches and flip-flops", "clock period", "address bits"],
        &["bits.gates"],
    ),
    (
        "bits.cpu",
        &["fetch, decode, execute", "instruction encoding"],
        &["bits.adder", "bits.memory"],
    ),
    (
        "bits.pipeline",
        &["pipelining", "branch prediction"],
        &["bits.cpu"],
    ),
    (
        "bits.cache",
        &["cache misses", "locality"],
        &["bits.cpu", "bits.bytes"],
    ),
    (
        "bits.parallel",
        &["SIMD", "Amdahl's law", "false sharing", "NUMA"],
        &["bits.pipeline", "bits.cache"],
    ),
    (
        "bits.lab",
        &["measuring on your own machine"],
        &["bits.floats", "bits.parallel"],
    ),
    // Fluent Linux.
    (
        "linux.shell",
        &[
            "shell expansion",
            "redirection and pipelines",
            "exit status",
        ],
        &[],
    ),
    (
        "linux.files",
        &["inodes and links", "permissions"],
        &["linux.shell"],
    ),
    (
        "linux.processes",
        &["processes and signals", "the scheduler and load"],
        &["linux.shell"],
    ),
    (
        "linux.syscalls",
        &["system calls", "buffering"],
        &["linux.processes", "linux.files"],
    ),
    (
        "linux.memory",
        &["virtual memory", "the page cache", "out-of-memory kills"],
        &["linux.syscalls", "bits.cache"],
    ),
    (
        "linux.lab-machine",
        &["reading a live machine"],
        &["linux.memory"],
    ),
    (
        "linux.remote",
        &["SSH keys and forwarding", "keeping work alive"],
        &["linux.shell"],
    ),
    (
        "linux.services",
        &["systemd units", "the journal"],
        &["linux.processes"],
    ),
    (
        "linux.containers",
        &["namespaces", "cgroups"],
        &["linux.processes", "linux.memory", "linux.files"],
    ),
    (
        "linux.network",
        &["addresses and prefixes", "routes", "sockets"],
        &["linux.syscalls", "bits.binary"],
    ),
    (
        "linux.inspect",
        &["finding the saturated resource"],
        &["linux.memory", "linux.network"],
    ),
    (
        "linux.lab-container",
        &["a service, a socket and a container by hand"],
        &["linux.services", "linux.containers", "linux.network"],
    ),
    // Systems programming in Rust.
    (
        "rust.ownership",
        &["ownership and moves", "borrowing"],
        &["bits.bytes"],
    ),
    (
        "rust.layout",
        &["size, alignment and padding", "where a value lives"],
        &["rust.ownership", "bits.cache"],
    ),
    (
        "rust.traits",
        &["generics and monomorphisation", "dynamic dispatch"],
        &["rust.layout"],
    ),
    (
        "rust.errors",
        &["error types", "panics and unwinding"],
        &["rust.traits"],
    ),
    (
        "rust.unsafe",
        &["undefined behaviour", "safety invariants"],
        &["rust.layout", "rust.errors"],
    ),
    (
        "rust.c",
        &["reading C", "compiling, linking and loading"],
        &["rust.layout"],
    ),
    (
        "rust.ffi",
        &["calling conventions", "who frees what across a boundary"],
        &["rust.c", "rust.unsafe"],
    ),
    (
        "rust.threads",
        &["threads, locks and channels", "data races and deadlock"],
        &["rust.ownership", "linux.processes"],
    ),
    (
        "rust.atomics",
        &["compare-exchange", "memory ordering"],
        &["rust.threads", "rust.unsafe"],
    ),
    (
        "rust.futures",
        &["futures, wakers and executors", "blocking in async code"],
        &["rust.threads", "rust.traits"],
    ),
    (
        "rust.lab",
        &["working with the compiler"],
        &["rust.ffi", "rust.atomics", "rust.futures"],
    ),
    // Performance engineering.
    (
        "performance.measuring",
        &["timing a program honestly", "cycles per element"],
        &["bits.cache", "rust.ownership"],
    ),
    (
        "performance.profiling",
        &["sampling profiles", "flame graphs", "hardware counters"],
        &["performance.measuring", "linux.inspect"],
    ),
    (
        "performance.layout",
        &["cache-friendly data layout"],
        &["performance.measuring", "rust.layout"],
    ),
    (
        "performance.loops",
        &["loop order", "blocking and tiling"],
        &["performance.layout"],
    ),
    (
        "performance.simd",
        &["vectorisation", "what stops the compiler vectorising"],
        &["performance.loops", "bits.parallel"],
    ),
    (
        "performance.roofline",
        &["arithmetic intensity", "the roofline"],
        &["performance.simd"],
    ),
    (
        "performance.bandwidth",
        &["memory bandwidth", "NUMA placement"],
        &["performance.roofline"],
    ),
    (
        "performance.sharing",
        &["false sharing", "lock contention"],
        &["performance.bandwidth", "rust.threads"],
    ),
    (
        "performance.precision",
        &["growth of rounding error"],
        &["bits.floats", "performance.measuring"],
    ),
    (
        "performance.scaling",
        &["Amdahl's and Gustafson's laws", "the serial fraction"],
        &["performance.sharing"],
    ),
    (
        "performance.lab",
        &["predict, then measure"],
        &[
            "performance.profiling",
            "performance.scaling",
            "performance.precision",
        ],
    ),
    // File formats and memory layout.
    (
        "formats.rows",
        &["row and column layouts", "row groups"],
        &["bits.bytes", "bits.cache"],
    ),
    (
        "formats.encodings",
        &["dictionary and run-length encoding", "varints and deltas"],
        &["formats.rows", "bits.signed"],
    ),
    (
        "formats.compression",
        &["Snappy blocks", "entropy", "codec speed against ratio"],
        &["formats.encodings"],
    ),
    (
        "formats.parquet",
        &[
            "the Parquet footer",
            "Thrift compact protocol",
            "data pages",
        ],
        &["formats.compression"],
    ),
    (
        "formats.nested",
        &["repetition and definition levels"],
        &["formats.parquet"],
    ),
    (
        "formats.skipping",
        &[
            "statistics and data skipping",
            "partitioning",
            "Bloom filters",
        ],
        &["formats.parquet"],
    ),
    (
        "formats.arrow",
        &["Arrow buffers", "zero-copy conversion"],
        &["formats.rows", "rust.layout"],
    ),
    (
        "formats.storage",
        &[
            "range requests on object storage",
            "file and row group sizes",
        ],
        &["formats.skipping"],
    ),
    (
        "formats.lab",
        &["taking a file apart"],
        &["formats.nested", "formats.arrow", "formats.storage"],
    ),
    // Query execution.
    (
        "query.plans",
        &["logical plans", "NULL and clause order"],
        &["formats.rows"],
    ),
    (
        "query.optimiser",
        &["predicate pushdown", "column pruning", "join order"],
        &["query.plans", "formats.skipping"],
    ),
    (
        "query.execution",
        &["Volcano and vectorised execution", "pipelines"],
        &["query.plans", "formats.arrow"],
    ),
    (
        "query.joins",
        &["hash join", "sort-merge join"],
        &["query.execution"],
    ),
    (
        "query.aggregation",
        &["hash aggregation", "hash tables and the cache"],
        &["query.joins", "bits.cache"],
    ),
    (
        "query.sorting",
        &["external merge sort", "top-N"],
        &["query.execution"],
    ),
    (
        "query.parallel",
        &["exchanges", "morsel-driven parallelism"],
        &["query.joins", "query.aggregation"],
    ),
    (
        "query.estimates",
        &["cardinality estimation", "cost models"],
        &["query.optimiser", "query.joins"],
    ),
    (
        "query.explain",
        &["reading a real engine's plan"],
        &["query.estimates", "query.parallel", "query.sorting"],
    ),
    ("query.lab", &["plans at a terminal"], &["query.explain"]),
    // Distributed dataflow.
    (
        "dataflow.partitions",
        &["jobs, stages and tasks", "partitions"],
        &["query.plans"],
    ),
    (
        "dataflow.dependencies",
        &["narrow and wide dependencies", "partitioners"],
        &["dataflow.partitions"],
    ),
    (
        "dataflow.shuffle",
        &["the shuffle"],
        &["dataflow.dependencies", "query.sorting"],
    ),
    (
        "dataflow.skew",
        &["skew and hot keys", "salting and broadcasting"],
        &["dataflow.shuffle", "query.joins"],
    ),
    (
        "dataflow.memory",
        &["executor memory regions", "spills"],
        &["dataflow.shuffle", "linux.memory"],
    ),
    (
        "dataflow.python",
        &["Python UDFs", "serialisation with pickle and Arrow"],
        &["dataflow.partitions", "formats.arrow"],
    ),
    (
        "dataflow.faults",
        &["lineage and recomputation", "retries and stragglers"],
        &["dataflow.shuffle"],
    ),
    (
        "dataflow.adaptive",
        &["adaptive query execution"],
        &["dataflow.skew", "query.estimates"],
    ),
    (
        "dataflow.ui",
        &["reading the Spark UI"],
        &["dataflow.memory", "dataflow.adaptive", "dataflow.faults"],
    ),
    (
        "dataflow.lab",
        &["a cluster on one machine"],
        &["dataflow.ui", "dataflow.python"],
    ),
    // Streaming and logs.
    (
        "streaming.log",
        &[
            "the append-only log",
            "segments and the index",
            "retention and compaction",
        ],
        &["linux.syscalls", "linux.memory"],
    ),
    (
        "streaming.groups",
        &["partitions and offsets", "consumer groups and rebalances"],
        &["streaming.log"],
    ),
    (
        "streaming.replication",
        &["acknowledgements", "the high watermark"],
        &["streaming.groups"],
    ),
    (
        "streaming.time",
        &["event time and processing time", "watermarks"],
        &["streaming.groups"],
    ),
    (
        "streaming.windows",
        &["windows", "late data", "state size"],
        &["streaming.time"],
    ),
    (
        "streaming.state",
        &["checkpoints and recovery"],
        &["streaming.windows", "dataflow.faults"],
    ),
    (
        "streaming.exactly",
        &["exactly-once processing", "two-phase commit"],
        &["streaming.state", "streaming.replication"],
    ),
    (
        "streaming.backpressure",
        &["backpressure", "queueing delay"],
        &["streaming.groups"],
    ),
    (
        "streaming.cdc",
        &["change data capture"],
        &["streaming.exactly"],
    ),
    (
        "streaming.lab",
        &["building and breaking a log"],
        &["streaming.replication", "streaming.backpressure"],
    ),
    // Lakehouse tables.
    (
        "lakehouse.files",
        &["why files are not a table"],
        &["formats.storage", "formats.skipping"],
    ),
    (
        "lakehouse.log",
        &["the transaction log", "atomic commits on object storage"],
        &["lakehouse.files", "streaming.log"],
    ),
    (
        "lakehouse.concurrency",
        &["optimistic concurrency", "isolation levels"],
        &["lakehouse.log"],
    ),
    (
        "lakehouse.snapshots",
        &["snapshots and time travel", "VACUUM and retention"],
        &["lakehouse.log"],
    ),
    (
        "lakehouse.deletes",
        &["copy-on-write", "deletion vectors"],
        &["lakehouse.snapshots", "lakehouse.concurrency"],
    ),
    // Parallel programming.
    (
        "parallel.races",
        &[
            "lost updates",
            "data race against race condition",
            "finding races with ThreadSanitizer",
        ],
        &["rust.atomics", "performance.sharing"],
    ),
    (
        "parallel.loops",
        &[
            "loop-carried dependences",
            "loop schedules",
            "parallel reductions",
            "first touch",
        ],
        &["parallel.races", "performance.precision"],
    ),
    (
        "parallel.stealing",
        &["work-stealing deques", "work and span", "task granularity"],
        &["parallel.loops"],
    ),
    (
        "parallel.messages",
        &[
            "ranks and SPMD",
            "message matching by source and tag",
            "eager and rendezvous protocols",
            "message cost from latency and bandwidth",
        ],
        &["parallel.stealing", "linux.network"],
    ),
    (
        "parallel.collectives",
        &[
            "collective operations",
            "binomial-tree broadcast",
            "reduction order",
            "counts and displacements",
        ],
        &["parallel.messages", "performance.scaling"],
    ),
    (
        "parallel.halo",
        &[
            "domain decomposition",
            "halo exchange",
            "surface against volume",
            "overlapping communication and computation",
        ],
        &["parallel.messages"],
    ),
    (
        "parallel.deadlock",
        &[
            "the four conditions for deadlock",
            "lock ordering",
            "exchanges that hang",
            "finding a hung program",
        ],
        &["parallel.halo", "parallel.collectives"],
    ),
    (
        "parallel.scaling",
        &[
            "designing a scaling experiment",
            "pinning threads and ranks",
            "what bends a scaling curve",
            "isoefficiency",
        ],
        &["performance.scaling", "parallel.halo"],
    ),
    (
        "parallel.lab",
        &["races, schedules and exchanges, run"],
        &["parallel.deadlock", "parallel.scaling"],
    ),
    // GPUs.
    (
        "gpus.why",
        &[
            "throughput against latency",
            "a GPU's break-even point",
            "the CUDA version stack",
        ],
        &["performance.scaling", "parallel.loops"],
    ),
    (
        "gpus.threads",
        &[
            "threads, blocks and grids",
            "the bounds guard",
            "warp divergence",
            "blocks resident on an SM",
        ],
        &["gpus.why"],
    ),
    (
        "gpus.memory",
        &[
            "memory spaces of a kernel",
            "shared-memory tiles and barriers",
            "bank conflicts",
            "PyTorch's memory numbers",
        ],
        &["gpus.threads", "parallel.halo"],
    ),
    (
        "gpus.transfers",
        &[
            "PCIe link bandwidth",
            "pinned and pageable memory",
            "streams and overlapped copies",
            "keeping data on the device",
        ],
        &["gpus.memory", "linux.memory"],
    ),
    (
        "gpus.kernel",
        &[
            "compiling and launching with nvcc",
            "late launch errors",
            "checking against the CPU with a tolerance",
            "atomics and tree reductions",
        ],
        &["gpus.transfers"],
    ),
    (
        "gpus.slow",
        &[
            "coalesced access and sectors",
            "occupancy",
            "memory-bound and compute-bound kernels",
            "naming a slow kernel's cause",
        ],
        &["gpus.kernel"],
    ),
    (
        "gpus.profiling",
        &[
            "timing kernels with events",
            "reading nvidia-smi",
            "Nsight Systems time lines",
            "Nsight Compute reports",
        ],
        &["gpus.slow"],
    ),
    (
        "gpus.tensor",
        &[
            "tensor cores",
            "TF32 and half precision on the GPU",
            "checking a library used tensor cores",
            "tensor-core shape conditions",
        ],
        &["gpus.profiling"],
    ),
    (
        "gpus.multi",
        &[
            "multi-GPU topology",
            "choosing visible devices",
            "peer-to-peer copies",
            "sharing a GPU with MPS and MIG",
        ],
        &["gpus.profiling", "parallel.collectives"],
    ),
    (
        "gpus.lab",
        &["a kernel profiled and repaired"],
        &["gpus.tensor"],
    ),
    // Distributed training.
    (
        "training.step",
        &[
            "the phases of a training step",
            "timing an asynchronous GPU",
            "loader and model ceilings",
            "the memory of a training step",
        ],
        &[
            "gpus.transfers",
            "gpus.profiling",
            "performance.scaling",
            "streaming.backpressure",
        ],
    ),
    (
        "training.loading",
        &[
            "DataLoader workers and prefetching",
            "shards against small files",
            "shuffle buffers",
            "a share of the data per rank",
        ],
        &[
            "training.step",
            "formats.storage",
            "formats.parquet",
            "linux.memory",
        ],
    ),
    (
        "training.averaging",
        &[
            "gradient averaging",
            "the global batch and the linear scaling rule",
            "synchronous against asynchronous training",
            "DDP's bucketed overlap",
        ],
        &[
            "training.loading",
            "parallel.collectives",
            "parallel.scaling",
            "performance.precision",
        ],
    ),
    (
        "training.allreduce",
        &[
            "ring and tree all-reduce",
            "the all-reduce cost of a step",
            "NCCL's choice of algorithm",
            "gradient compression",
        ],
        &["training.averaging", "gpus.multi", "parallel.lab"],
    ),
    (
        "training.splits",
        &[
            "bytes a parameter costs in training",
            "ZeRO stages and FSDP",
            "tensor and pipeline parallelism",
            "offloading and activation checkpointing",
        ],
        &["training.allreduce"],
    ),
    (
        "training.checkpoints",
        &[
            "what a checkpoint must hold",
            "atomic checkpoint writes",
            "Young's checkpoint interval",
            "requeueing before pre-emption",
        ],
        &[
            "training.splits",
            "linux.processes",
            "linux.files",
            "streaming.state",
        ],
    ),
    (
        "training.precision",
        &[
            "fp16 and bfloat16 ranges",
            "autocast and loss scaling",
            "gradient accumulation",
        ],
        &["training.checkpoints", "gpus.tensor"],
    ),
    (
        "training.wall",
        &[
            "efficiency and the Karp-Flatt fraction",
            "naming the wall of a scaling curve",
            "time and GPU-hours to a target loss",
            "reporting a scaling curve",
        ],
        &["training.precision"],
    ),
    (
        "training.lab",
        &["gradient averaging over sockets", "DDP on your own laptops"],
        &["training.wall", "performance.layout", "performance.simd"],
    ),
    // Inference serving.
    (
        "serving.latency",
        &[
            "latency percentiles and histograms",
            "M/M/1 and M/D/1 waiting",
            "Little's law",
            "TTFT, inter-token latency and goodput",
        ],
        &["performance.measuring", "streaming.backpressure"],
    ),
    (
        "serving.batching",
        &[
            "dynamic batching",
            "padding and bucketing",
            "continuous batching",
        ],
        &["serving.latency", "performance.roofline"],
    ),
    (
        "serving.kvcache",
        &[
            "the key-value cache",
            "prefill and decode",
            "paged cache blocks",
            "prefix caching",
        ],
        &["serving.batching", "linux.memory"],
    ),
    (
        "serving.quantisation",
        &[
            "affine quantisation and its error",
            "per-channel and per-block scales",
            "GGUF's bits a weight",
            "the bandwidth ceiling on decode",
        ],
        &[
            "serving.kvcache",
            "performance.bandwidth",
            "performance.precision",
        ],
    ),
    (
        "serving.queues",
        &[
            "bounded queues and deadlines",
            "load shedding",
            "token bucket rate limits",
            "retries and metastable failure",
        ],
        &["serving.quantisation", "rust.threads"],
    ),
    (
        "serving.autoscaling",
        &[
            "the HorizontalPodAutoscaler's formula",
            "the metric a model server scales on",
            "the stages of a cold start",
            "scale to zero and warm floors",
        ],
        &["serving.queues"],
    ),
    (
        "serving.loadtest",
        &[
            "open and closed load loops",
            "coordinated omission",
            "the knee of the throughput-latency curve",
            "a capacity plan that survives a lost replica",
        ],
        &["serving.autoscaling", "parallel.scaling"],
    ),
    (
        "serving.lab",
        &[
            "serving a real model with vLLM",
            "a load test at a terminal",
        ],
        &["serving.loadtest"],
    ),
    // Schedulers: Slurm and Kubernetes.
    (
        "schedulers.jobs",
        &[
            "jobs, steps and tasks",
            "partitions and time limits",
            "pending reasons and job states",
            "job arrays",
        ],
        &["linux.processes", "parallel.messages", "training.averaging"],
    ),
    (
        "schedulers.backfill",
        &[
            "multifactor priority",
            "fair share and decaying usage",
            "EASY and conservative backfill",
            "honest time limits",
        ],
        &["schedulers.jobs"],
    ),
    (
        "schedulers.resources",
        &[
            "consumable resources and TRES",
            "core binding and NUMA placement",
            "cgroups holding a job to its allocation",
            "GRES and GPU shards",
        ],
        &[
            "schedulers.backfill",
            "linux.containers",
            "performance.bandwidth",
        ],
    ),
    (
        "schedulers.daemons",
        &[
            "slurmctld, slurmd and slurmdbd",
            "what each daemon's failure stops",
            "when a silent node goes DOWN",
            "upgrade order",
        ],
        &["schedulers.resources", "linux.services"],
    ),
    (
        "schedulers.kubernetes",
        &[
            "control loops over declared state",
            "filtering and scoring nodes",
            "QoS classes and eviction",
            "gang scheduling",
        ],
        &["schedulers.daemons"],
    ),
    (
        "schedulers.gpus",
        &[
            "device plugins",
            "time-slicing, MPS and MIG",
            "Dynamic Resource Allocation",
            "keeping a job's GPUs together",
        ],
        &[
            "schedulers.kubernetes",
            "schedulers.resources",
            "gpus.multi",
            "training.allreduce",
        ],
    ),
    (
        "schedulers.batch",
        &[
            "queues and quotas in Kueue",
            "borrowing and reclaim in a cohort",
            "dominant resource fairness",
            "admission checks",
        ],
        &["schedulers.gpus", "schedulers.backfill"],
    ),
    (
        "schedulers.stacks",
        &[
            "environment modules and Lmod",
            "Spack specs and concretisation",
            "EasyBuild toolchains",
            "CPU targets for a binary",
        ],
        &[
            "schedulers.batch",
            "rust.c",
            "performance.simd",
            "parallel.messages",
        ],
    ),
    (
        "schedulers.apptainer",
        &[
            "single-file images",
            "running a container as yourself",
            "CUDA driver compatibility",
            "hybrid MPI in a container",
        ],
        &["schedulers.stacks", "schedulers.resources", "gpus.kernel"],
    ),
    (
        "schedulers.lab",
        &[
            "installing Slurm with MUNGE and slurmdbd",
            "breaking a cluster on purpose",
        ],
        &[
            "schedulers.apptainer",
            "schedulers.daemons",
            "schedulers.backfill",
        ],
    ),
    // Networks and interconnects.
    (
        "networks.frames",
        &[
            "protocol headers byte by byte",
            "the Internet checksum",
            "MTU and goodput",
            "VLAN tags and tunnels",
        ],
        &["linux.network", "bits.bytes", "training.allreduce"],
    ),
    (
        "networks.tcp",
        &[
            "sequence numbers and cumulative ACKs",
            "the receive window",
            "retransmission timeout and SACK",
            "congestion windows",
        ],
        &["networks.frames"],
    ),
    (
        "networks.kernel",
        &[
            "the receive path through NAPI",
            "interrupt coalescing",
            "segmentation and receive offloads",
            "kernel bypass and zero copy",
        ],
        &[
            "networks.tcp",
            "linux.syscalls",
            "performance.bandwidth",
            "bits.cache",
        ],
    ),
    (
        "networks.rdma",
        &[
            "queue pairs and completion queues",
            "one-sided RDMA operations",
            "memory registration",
            "GPUDirect RDMA",
        ],
        &["networks.kernel", "gpus.transfers", "gpus.multi"],
    ),
    (
        "networks.fabrics",
        &[
            "credit-based flow control",
            "priority flow control",
            "RoCEv2 packets",
            "DCQCN",
        ],
        &["networks.rdma", "networks.tcp", "streaming.backpressure"],
    ),
    (
        "networks.topologies",
        &[
            "fat trees and switch radix",
            "bisection bandwidth and tapering",
            "ECMP and rails",
            "dragonfly routing",
        ],
        &["networks.fabrics", "training.allreduce", "gpus.multi"],
    ),
    (
        "networks.measuring",
        &[
            "latency percentiles and the tail",
            "coordinated omission",
            "jitter",
            "bus bandwidth",
        ],
        &["networks.topologies", "performance.measuring"],
    ),
    (
        "networks.lab",
        &["packet captures", "delay and loss with netem", "soft RoCE"],
        &["networks.measuring", "networks.kernel", "networks.fabrics"],
    ),
    // Storage systems.
    (
        "storage.device",
        &[
            "seek and rotation",
            "flash translation and write amplification",
            "volatile write cache, Flush and FUA",
            "queue depth and Little's law",
        ],
        &["linux.memory", "networks.rdma"],
    ),
    (
        "storage.localfs",
        &[
            "extents and block maps",
            "journaling and data modes",
            "what fsync promises",
            "replacing a file atomically",
        ],
        &["storage.device", "linux.files", "linux.syscalls"],
    ),
    (
        "storage.raid",
        &[
            "RAID levels and parity",
            "the small write and the write hole",
            "Reed-Solomon codes",
            "rebuild time and risk",
        ],
        &["storage.localfs", "bits.gates"],
    ),
    (
        "storage.parallel",
        &[
            "metadata servers and storage servers",
            "a file's layout",
            "the metadata server as a wall",
            "small files",
        ],
        &[
            "storage.raid",
            "networks.rdma",
            "training.loading",
            "linux.files",
        ],
    ),
    (
        "storage.striping",
        &[
            "stripe size and count",
            "N-to-1 and N-to-N patterns",
            "locks on a shared file",
            "collective I/O",
        ],
        &[
            "storage.parallel",
            "performance.sharing",
            "parallel.collectives",
            "formats.storage",
        ],
    ),
    (
        "storage.objects",
        &[
            "CRUSH placement",
            "placement groups",
            "data moved when servers change",
            "replicated and erasure-coded pools",
        ],
        &[
            "storage.parallel",
            "formats.storage",
            "streaming.replication",
        ],
    ),
    (
        "storage.bursts",
        &[
            "checkpoint time at real bandwidth",
            "Young's and Daly's intervals",
            "burst buffers and draining",
        ],
        &[
            "storage.objects",
            "training.checkpoints",
            "schedulers.daemons",
            "linux.memory",
        ],
    ),
    (
        "storage.benchmark",
        &[
            "page cache and dirty-page traps",
            "a drive's steady state",
            "repeated runs and their spread",
            "IOR, mdtest and IO500",
        ],
        &["storage.bursts", "networks.measuring", "storage.device"],
    ),
    (
        "storage.lab",
        &["building and failing a RAID array", "deploying BeeGFS"],
        &["storage.benchmark", "storage.raid", "storage.striping"],
    ),
    // Operating a cluster.
    (
        "operations.netboot",
        &[
            "PXE and DHCP boot",
            "TFTP and HTTP boot files",
            "iPXE chain-loading",
            "pacing a fleet's boot",
        ],
        &["schedulers.daemons", "networks.frames"],
    ),
    (
        "operations.config",
        &[
            "stateless images and overlays",
            "idempotent configuration",
            "configuration drift",
            "rolling a change in batches",
        ],
        &["operations.netboot", "linux.remote"],
    ),
    (
        "operations.metrics",
        &[
            "counters, gauges and histograms",
            "rate over counter resets",
            "percentiles from buckets",
            "alerts and burn rates",
        ],
        &[
            "operations.config",
            "linux.services",
            "linux.inspect",
            "networks.measuring",
        ],
    ),
    (
        "operations.gpuhealth",
        &[
            "Xid errors",
            "row remapping",
            "clock throttle reasons",
            "a node health decision table",
        ],
        &[
            "operations.metrics",
            "schedulers.gpus",
            "training.allreduce",
        ],
    ),
    (
        "operations.failure",
        &[
            "failure rate of a job on N nodes",
            "MTBF, MTTR and availability",
            "confidence on a rate from few events",
            "correlated and gray failures",
        ],
        &["operations.gpuhealth", "storage.bursts", "storage.raid"],
    ),
    (
        "operations.upgrades",
        &[
            "maintenance windows and rolling upgrades",
            "version skew rules",
            "draining under a disruption budget",
            "canaries and waves",
        ],
        &[
            "operations.failure",
            "operations.config",
            "schedulers.daemons",
            "schedulers.kubernetes",
        ],
    ),
    (
        "operations.security",
        &[
            "shared directory modes",
            "the /tmp race",
            "the cluster's shared key",
            "expiring SSH certificates",
        ],
        &[
            "operations.upgrades",
            "linux.files",
            "linux.remote",
            "schedulers.apptainer",
        ],
    ),
    (
        "operations.capacity",
        &[
            "utilisation in node-hours",
            "waiting near full load",
            "accounting and billing weights",
            "energy in kWh and euros",
        ],
        &[
            "operations.security",
            "schedulers.jobs",
            "schedulers.backfill",
            "schedulers.resources",
        ],
    ),
    (
        "operations.lab",
        &[
            "an exporter and rate by hand",
            "pressure inside a cgroup",
            "alerts firing on real machines",
        ],
        &[
            "operations.capacity",
            "operations.netboot",
            "operations.metrics",
            "linux.containers",
        ],
    ),
    // Datacentre and hardware.
    (
        "datacentre.server",
        &[
            "memory channels and DIMM population",
            "sockets and NUMA nodes",
            "PCIe generations and lanes",
            "a machine's firmware tables",
        ],
        &["performance.bandwidth"],
    ),
    (
        "datacentre.gpuserver",
        &[
            "GPU baseboards and NVLink",
            "one NIC per GPU",
            "power supplies at N+N",
            "a GPU server's airflow",
        ],
        &[
            "datacentre.server",
            "gpus.multi",
            "networks.topologies",
            "training.allreduce",
        ],
    ),
    (
        "datacentre.power",
        &[
            "power stages and their losses",
            "N+1 and 2N redundancy",
            "kVA against kW",
            "what PUE sees",
        ],
        &["datacentre.gpuserver"],
    ),
    (
        "datacentre.cooling",
        &[
            "air or water for a heat load",
            "inlet temperature classes",
            "aisle containment",
            "cold-plate loops",
        ],
        &["datacentre.power", "operations.gpuhealth"],
    ),
    (
        "datacentre.racks",
        &[
            "rack units and weight",
            "copper, AOC or fibre by reach",
            "optical link budget",
            "fibre length as latency",
        ],
        &[
            "datacentre.cooling",
            "networks.topologies",
            "networks.fabrics",
        ],
    ),
    (
        "datacentre.bmc",
        &[
            "the baseboard management controller",
            "the Redfish tree",
            "IPMI sensor records and the SEL",
            "a separate management network",
        ],
        &["datacentre.racks", "bits.signed"],
    ),
    (
        "datacentre.firmware",
        &[
            "firmware inventory",
            "update order that cannot brick",
            "secure and measured boot",
            "burn-in planning",
        ],
        &["datacentre.bmc", "operations.config", "operations.failure"],
    ),
    (
        "datacentre.errors",
        &[
            "machine-check status words",
            "EDAC errors to a DIMM slot",
            "SMART and NVMe health as evidence",
            "PCIe links trained low",
        ],
        &[
            "datacentre.firmware",
            "datacentre.server",
            "operations.gpuhealth",
            "storage.device",
        ],
    ),
    (
        "datacentre.safety",
        &[
            "site induction",
            "electrical isolation",
            "lifting and rack tipping",
            "fire suppression and oxygen-reduced rooms",
        ],
        &["datacentre.errors"],
    ),
    (
        "datacentre.lab",
        &[
            "inventory from sysfs and firmware",
            "a Redfish service on loopback",
            "a short burn-in on your own laptops",
        ],
        &["datacentre.safety", "datacentre.bmc"],
    ),
    // Quantum computing for infrastructure people.
    (
        "quantum.qubit",
        &[
            "amplitudes and measurement",
            "one-qubit gates on the Bloch sphere",
            "interference",
            "shots and their error",
        ],
        &["performance.profiling"],
    ),
    (
        "quantum.gates",
        &[
            "2^n amplitudes for n qubits",
            "the pair loop",
            "controlled gates",
            "circuit width and depth",
        ],
        &["quantum.qubit", "bits.binary"],
    ),
    (
        "quantum.entanglement",
        &[
            "product and entangled states",
            "measuring one qubit of several",
            "CHSH correlations",
        ],
        &["quantum.gates"],
    ),
    (
        "quantum.simulation",
        &[
            "statevector memory",
            "a gate as a pass over memory",
            "splitting a statevector over threads and ranks",
            "simulation methods beyond the vector",
        ],
        &[
            "quantum.entanglement",
            "performance.bandwidth",
            "performance.precision",
            "parallel.messages",
        ],
    ),
    (
        "quantum.uses",
        &[
            "Grover's search",
            "period finding",
            "when a speed-up pays",
            "error-correction overhead",
        ],
        &["quantum.entanglement"],
    ),
    (
        "quantum.hardware",
        &[
            "qubit technologies and fidelities",
            "what a QPU asks of the hall",
            "a hybrid job's wall time",
            "scheduling around calibration",
        ],
        &["quantum.uses", "schedulers.backfill", "datacentre.cooling"],
    ),
    (
        "quantum.lab",
        &[
            "a simulator of one file",
            "a gate's memory and time measured",
            "the spread of sampled counts",
        ],
        &[
            "quantum.hardware",
            "quantum.simulation",
            "performance.measuring",
        ],
    ),
    // Capstone.
    (
        "capstone.design",
        &[
            "objectives as numbers",
            "back-of-the-envelope estimates",
            "a latency budget across stages",
            "alternatives turned down",
        ],
        &[
            "serving.latency",
            "lakehouse.snapshots",
            "formats.compression",
        ],
    ),
    (
        "capstone.data",
        &[
            "hand-over contracts",
            "idempotent table commits",
            "freshness against the commit interval",
            "a training snapshot by version",
        ],
        &[
            "capstone.design",
            "streaming.time",
            "streaming.exactly",
            "lakehouse.concurrency",
        ],
    ),
    (
        "capstone.training",
        &[
            "a batch job with a deadline",
            "work split into parts that merge",
            "lineage and a publication gate",
        ],
        &[
            "capstone.data",
            "schedulers.jobs",
            "training.loading",
            "training.checkpoints",
        ],
    ),
    (
        "capstone.serving",
        &[
            "tail latency from utilisation",
            "refusing rather than answering late",
            "replicas with a spare",
            "a canary sized by calculation",
        ],
        &[
            "capstone.training",
            "serving.latency",
            "serving.queues",
            "serving.loadtest",
        ],
    ),
    (
        "capstone.operations",
        &[
            "signals of each path",
            "an error budget in minutes and requests",
            "multiwindow burn-rate alerts",
            "a failure drill with a hypothesis",
        ],
        &["capstone.serving", "capstone.data", "operations.metrics"],
    ),
    (
        "capstone.report",
        &[
            "claims with their conditions",
            "intervals instead of means",
            "a baseline that may win",
            "a result anyone can repeat",
        ],
        &[
            "capstone.operations",
            "performance.measuring",
            "performance.scaling",
        ],
    ),
    (
        "capstone.lab",
        &[
            "open-loop against closed-loop load",
            "a bounded queue under overload",
            "a drill's budget from two scrapes",
        ],
        &["capstone.report", "serving.loadtest"],
    ),
];

type Test = (&'static str, &'static str, &'static [&'static str]);

/// `(build, milestone, the lessons its test leans on)`.
const TESTS: &[Test] = &[
    ("riscv", "m1_decode", &["bits.cpu", "bits.bytes"]),
    ("riscv", "m2_arithmetic", &["bits.adder", "bits.signed"]),
    ("riscv", "m3_memory", &["bits.bytes", "bits.memory"]),
    ("riscv", "m4_control", &["bits.cpu"]),
    ("riscv", "m5_programs", &["bits.cpu"]),
    ("riscv", "m6_elf", &["bits.bytes"]),
    ("riscv", "m7_cache", &["bits.cache"]),
    ("container", "m1_spec", &["linux.shell"]),
    ("container", "m2_cgroup", &["linux.containers"]),
    ("container", "m3_tar", &["linux.files"]),
    (
        "container",
        "m4_layers",
        &["linux.files", "linux.containers"],
    ),
    ("container", "m5_mounts", &["linux.containers"]),
    ("container", "m6_init", &["linux.processes"]),
    ("container", "m7_namespaces", &["linux.containers"]),
    (
        "container",
        "m8_run",
        &["linux.containers", "linux.syscalls"],
    ),
    ("runtime", "m1_bump", &["rust.layout", "rust.unsafe"]),
    ("runtime", "m2_free_list", &["rust.unsafe"]),
    ("runtime", "m3_global", &["rust.unsafe", "rust.layout"]),
    ("runtime", "m4_pool", &["rust.threads"]),
    ("runtime", "m5_map", &["rust.threads", "rust.errors"]),
    ("runtime", "m6_spsc", &["rust.atomics"]),
    ("runtime", "m7_mpmc", &["rust.atomics", "rust.threads"]),
    ("matmul", "m1_naive", &["performance.measuring"]),
    (
        "matmul",
        "m2_ikj",
        &["performance.loops", "performance.measuring"],
    ),
    ("matmul", "m3_blocked", &["performance.loops"]),
    (
        "matmul",
        "m4_packed",
        &["performance.layout", "performance.loops"],
    ),
    ("matmul", "m5_simd", &["performance.simd"]),
    (
        "matmul",
        "m6_threads",
        &["performance.bandwidth", "performance.sharing"],
    ),
    (
        "matmul",
        "m7_study",
        &["performance.roofline", "performance.scaling"],
    ),
    ("parquet", "m1_thrift", &["formats.parquet"]),
    ("parquet", "m2_footer", &["formats.parquet"]),
    ("parquet", "m3_values", &["formats.encodings"]),
    (
        "parquet",
        "m4_pages",
        &["formats.parquet", "formats.nested"],
    ),
    ("parquet", "m5_snappy", &["formats.compression"]),
    (
        "parquet",
        "m6_reading_less",
        &["formats.skipping", "formats.storage"],
    ),
    ("parquet", "m7_v2_delta", &["formats.encodings"]),
    (
        "engine",
        "m1_columns",
        &["formats.arrow", "query.execution"],
    ),
    ("engine", "m2_volcano", &["query.execution"]),
    ("engine", "m3_vectors", &["query.execution"]),
    ("engine", "m4_aggregate", &["query.aggregation"]),
    ("engine", "m5_join", &["query.joins"]),
    ("engine", "m6_top_n", &["query.sorting"]),
    ("engine", "m7_optimiser", &["query.optimiser"]),
    ("engine", "m8_parallel", &["query.parallel"]),
    ("mapreduce", "m1_wire", &["dataflow.shuffle"]),
    (
        "mapreduce",
        "m2_local",
        &["dataflow.partitions", "dataflow.dependencies"],
    ),
    ("mapreduce", "m3_map_side", &["dataflow.shuffle"]),
    ("mapreduce", "m4_reduce_side", &["dataflow.shuffle"]),
    ("mapreduce", "m5_network", &["dataflow.shuffle"]),
    ("mapreduce", "m6_faults", &["dataflow.faults"]),
    ("mapreduce", "m7_skew", &["dataflow.skew"]),
    ("log", "m1_record", &["streaming.log"]),
    ("log", "m2_log", &["streaming.log"]),
    (
        "log",
        "m3_recovery",
        &["streaming.log", "streaming.replication"],
    ),
    ("log", "m4_topic", &["streaming.log"]),
    ("log", "m5_groups", &["streaming.groups"]),
    (
        "log",
        "m6_windows",
        &["streaming.windows", "streaming.time"],
    ),
    ("log", "m7_checkpoints", &["streaming.state"]),
    ("heat", "m1_serial", &["parallel.loops"]),
    (
        "heat",
        "m2_threads",
        &["parallel.loops", "performance.precision"],
    ),
    ("heat", "m3_decomposition", &["parallel.halo"]),
    (
        "heat",
        "m4_messages",
        &["parallel.messages", "linux.network", "parallel.deadlock"],
    ),
    ("heat", "m5_halo", &["parallel.halo", "parallel.deadlock"]),
    ("heat", "m6_collectives", &["parallel.collectives"]),
    (
        "heat",
        "m7_study",
        &["parallel.scaling", "performance.scaling"],
    ),
    ("cuda", "m1_launch", &["gpus.threads", "gpus.kernel"]),
    ("cuda", "m2_executor", &["gpus.kernel", "rust.futures"]),
    ("cuda", "m3_shared", &["gpus.memory", "performance.loops"]),
    ("cuda", "m4_conv", &["gpus.memory", "parallel.halo"]),
    ("cuda", "m5_reduce_hist", &["gpus.kernel", "parallel.races"]),
    ("cuda", "m6_analysis", &["gpus.slow", "gpus.profiling"]),
    (
        "cuda",
        "m7_data",
        &["performance.precision", "bits.bytes", "gpus.transfers"],
    ),
    (
        "ddp",
        "m1_training",
        &["training.step", "training.precision"],
    ),
    ("ddp", "m2_sampler", &["training.loading"]),
    (
        "ddp",
        "m3_averaging",
        &["training.averaging", "performance.precision"],
    ),
    (
        "ddp",
        "m4_allreduce",
        &[
            "training.allreduce",
            "parallel.messages",
            "parallel.deadlock",
        ],
    ),
    (
        "ddp",
        "m5_ddp",
        &[
            "training.averaging",
            "training.allreduce",
            "training.loading",
        ],
    ),
    (
        "ddp",
        "m6_checkpoint",
        &["training.checkpoints", "linux.files"],
    ),
    (
        "ddp",
        "m7_precision",
        &["training.precision", "bits.floats"],
    ),
    (
        "serve",
        "m1_histogram",
        &["serving.latency", "serving.loadtest"],
    ),
    ("serve", "m2_kv_cache", &["serving.kvcache"]),
    ("serve", "m3_paged", &["serving.kvcache", "linux.memory"]),
    ("serve", "m4_queue", &["serving.queues"]),
    ("serve", "m5_batcher", &["serving.batching"]),
    (
        "serve",
        "m6_continuous",
        &["serving.batching", "serving.kvcache"],
    ),
    (
        "serve",
        "m7_server",
        &["serving.loadtest", "serving.queues", "rust.threads"],
    ),
    ("rudp", "m1_wire", &["networks.frames", "bits.bytes"]),
    ("rudp", "m2_window", &["networks.tcp"]),
    ("rudp", "m3_sack", &["networks.tcp"]),
    ("rudp", "m4_rto", &["networks.tcp"]),
    ("rudp", "m5_flow", &["networks.tcp"]),
    ("rudp", "m6_reno", &["networks.tcp"]),
    ("rudp", "m7_cubic", &["networks.tcp"]),
    ("rudp", "m8_udp", &["networks.kernel", "linux.network"]),
    (
        "pfs",
        "m1_wire",
        &["storage.parallel", "networks.frames", "streaming.lab"],
    ),
    (
        "pfs",
        "m2_namespace",
        &["storage.parallel", "storage.localfs", "linux.files"],
    ),
    ("pfs", "m3_layout", &["storage.striping"]),
    (
        "pfs",
        "m4_data",
        &["storage.parallel", "storage.striping", "storage.device"],
    ),
    ("pfs", "m5_mirror", &["storage.raid", "storage.objects"]),
    ("pfs", "m6_erasure", &["storage.raid"]),
    (
        "pfs",
        "m7_bench",
        &["storage.benchmark", "storage.striping", "storage.parallel"],
    ),
    ("backfill", "m1_trace", &["schedulers.jobs"]),
    (
        "backfill",
        "m2_resources",
        &["schedulers.resources", "schedulers.jobs"],
    ),
    ("backfill", "m3_profile", &["schedulers.backfill"]),
    ("backfill", "m4_easy", &["schedulers.backfill"]),
    ("backfill", "m5_conservative", &["schedulers.backfill"]),
    ("backfill", "m6_priority", &["schedulers.backfill"]),
    (
        "backfill",
        "m7_reservations",
        &["schedulers.jobs", "schedulers.backfill"],
    ),
    (
        "backfill",
        "m8_measures",
        &["schedulers.backfill", "schedulers.jobs"],
    ),
    ("watch", "m1_exposition", &["operations.metrics"]),
    (
        "watch",
        "m2_store",
        &["operations.metrics", "formats.encodings", "bits.floats"],
    ),
    ("watch", "m3_scrape_select", &["operations.metrics"]),
    ("watch", "m4_functions", &["operations.metrics"]),
    (
        "watch",
        "m5_aggregate_operators",
        &["operations.metrics", "operations.capacity"],
    ),
    ("watch", "m6_alerting", &["operations.metrics"]),
    (
        "watch",
        "m7_drill",
        &[
            "operations.gpuhealth",
            "operations.failure",
            "operations.metrics",
        ],
    ),
    ("watch", "m8_http", &["operations.metrics", "linux.network"]),
    ("hwdoc", "m1_smbios", &["datacentre.server", "bits.bytes"]),
    ("hwdoc", "m2_ipmi", &["datacentre.bmc", "bits.signed"]),
    (
        "hwdoc",
        "m3_nvme",
        &["datacentre.errors", "storage.device", "bits.bytes"],
    ),
    (
        "hwdoc",
        "m4_kernel",
        &[
            "datacentre.errors",
            "datacentre.gpuserver",
            "datacentre.server",
        ],
    ),
    ("hwdoc", "m5_redfish", &["datacentre.bmc"]),
    (
        "hwdoc",
        "m6_diagnosis",
        &["datacentre.errors", "datacentre.power", "datacentre.bmc"],
    ),
    (
        "hwdoc",
        "m7_fleet",
        &["datacentre.firmware", "datacentre.errors"],
    ),
    ("hwdoc", "m8_http", &["datacentre.bmc", "linux.network"]),
    (
        "qsim",
        "m1_state",
        &["quantum.qubit", "quantum.gates", "quantum.simulation"],
    ),
    ("qsim", "m2_gates", &["quantum.gates", "quantum.qubit"]),
    ("qsim", "m3_controlled", &["quantum.gates"]),
    (
        "qsim",
        "m4_known",
        &["quantum.entanglement", "quantum.uses"],
    ),
    (
        "qsim",
        "m5_measure",
        &["quantum.entanglement", "quantum.qubit", "quantum.lab"],
    ),
    (
        "qsim",
        "m6_parallel",
        &["quantum.simulation", "quantum.lab"],
    ),
    ("qsim", "m7_qasm", &["quantum.gates", "quantum.hardware"]),
    ("platform", "m1_log", &["capstone.data", "streaming.groups"]),
    (
        "platform",
        "m2_table",
        &["capstone.data", "lakehouse.log", "lakehouse.snapshots"],
    ),
    (
        "platform",
        "m3_ingest",
        &["capstone.data", "streaming.exactly"],
    ),
    (
        "platform",
        "m4_training",
        &[
            "capstone.training",
            "dataflow.dependencies",
            "dataflow.faults",
        ],
    ),
    (
        "platform",
        "m5_registry",
        &["capstone.training", "lakehouse.log"],
    ),
    (
        "platform",
        "m6_server",
        &["capstone.serving", "serving.queues"],
    ),
    (
        "platform",
        "m7_metrics",
        &["capstone.operations", "operations.metrics"],
    ),
    ("platform", "m8_drill", &["capstone.operations"]),
];

/// Every lesson id, in the order of the curriculum.
fn order() -> Vec<String> {
    map::stages()
        .into_iter()
        .flat_map(|s| s.courses)
        .flat_map(|c| (c.lessons)())
        .map(|l| l.id)
        .collect()
}

/// The line of `lesson`. Without one: it stands on the lesson before it
/// in its course (nothing, for a course's first) and names no ideas.
pub fn link(lesson: &str) -> Link {
    if let Some((id, concepts, requires)) = LINES.iter().find(|line| line.0 == lesson) {
        return Link {
            lesson: (*id).to_owned(),
            concepts: concepts.to_vec(),
            requires: requires.iter().map(|r| (*r).to_owned()).collect(),
        };
    }
    Link {
        lesson: lesson.to_owned(),
        concepts: Vec::new(),
        requires: before_in_course(lesson).into_iter().collect(),
    }
}

/// The lesson before `lesson` in its course.
fn before_in_course(lesson: &str) -> Option<String> {
    let (course, _) = map::course(lesson.split_once('.')?.0)?;
    let lessons = (course.lessons)();
    let at = lessons.iter().position(|l| l.id == lesson)?;
    at.checked_sub(1).map(|i| lessons[i].id.clone())
}

/// The lessons the test of `milestone` in `build` leans on. Without a
/// line: none are named, and the caller falls back on the build's course.
pub fn test_lessons(build: &str, milestone: &str) -> Vec<&'static str> {
    TESTS
        .iter()
        .find(|t| t.0 == build && t.1 == milestone)
        .map(|t| t.2.to_vec())
        .unwrap_or_default()
}

/// The lines of every lesson there is, in the order of the curriculum.
pub fn all() -> Vec<Link> {
    order().iter().map(|id| link(id)).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn every_line_names_lessons_that_exist_and_come_earlier() {
        let order = order();
        let at: BTreeMap<&str, usize> = order
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();
        for (lesson, concepts, requires) in LINES {
            let here = at
                .get(lesson)
                .unwrap_or_else(|| panic!("{lesson} has a line and no lesson"));
            assert!(!concepts.is_empty(), "{lesson} names no idea");
            for before in *requires {
                let there = at
                    .get(before)
                    .unwrap_or_else(|| panic!("{lesson} stands on {before}, which does not exist"));
                // Earlier in the curriculum: so there can be no circle.
                assert!(there < here, "{lesson} stands on the later {before}");
            }
        }
        let lines = LINES.iter().filter(|l| at.contains_key(l.0)).count();
        assert_eq!(lines, LINES.len());
    }

    #[test]
    fn a_lesson_without_a_line_stands_on_the_one_before() {
        // Made-up ids: nothing is promised about them, and nothing breaks.
        assert_eq!(link("nothing.here").requires, Vec::<String>::new());
        assert_eq!(link("bits.nothing").requires, Vec::<String>::new());
        assert!(link("bits.nothing").concepts.is_empty());
        // Every real lesson has a usable line, written or not.
        let order = order();
        for line in all() {
            for before in &line.requires {
                assert!(order.contains(before), "{}: {before}", line.lesson);
                assert_ne!(*before, line.lesson);
            }
        }
        // The fallback itself: the lesson before, and nothing for a first.
        let lessons = map::course("bits")
            .map(|(c, _)| (c.lessons)())
            .expect("bits");
        assert_eq!(
            before_in_course(&lessons[1].id),
            Some(lessons[0].id.clone())
        );
        assert_eq!(before_in_course(&lessons[0].id), None);
    }

    #[test]
    fn every_test_line_names_a_real_milestone_and_real_lessons() {
        let order = order();
        for (build, milestone, lessons) in TESTS {
            let project = crate::build(build).unwrap_or_else(|| panic!("{build} is not a build"));
            assert!(
                project.milestones.iter().any(|m| m.id == *milestone),
                "{build} has no milestone {milestone}"
            );
            assert!(!lessons.is_empty());
            for lesson in *lessons {
                assert!(order.iter().any(|id| id == lesson), "{build}: {lesson}");
            }
        }
        assert!(test_lessons("riscv", "nothing").is_empty());
        assert_eq!(test_lessons("riscv", "m7_cache"), ["bits.cache"]);
    }
}
