//! The curriculum: five stages, nineteen courses and a capstone, in the
//! order they are taken. A course whose lessons are not written yet is
//! here with its plan, so the map shows the whole road.

use learn_types::{Build, Lesson, Reading};

/// A course as the content defines it.
#[derive(Clone, Debug)]
pub struct CourseDef {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// Hours for the whole course, the build included (an estimate).
    pub hours: u32,
    pub outcomes: &'static [&'static str],
    /// What it covers, lesson by lesson, while it is only planned.
    pub topics: &'static [&'static str],
    /// The build's name and what it is, while it is only planned.
    pub build: (&'static str, &'static str),
    pub lessons: fn() -> Vec<Lesson>,
    pub project: Option<fn() -> Build>,
    pub reading: fn() -> Vec<Reading>,
}

#[derive(Clone, Debug)]
pub struct StageDef {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub courses: Vec<CourseDef>,
}

fn none() -> Vec<Lesson> {
    Vec::new()
}

fn no_reading() -> Vec<Reading> {
    Vec::new()
}

/// A course that is planned and not written.
const fn planned(
    id: &'static str,
    title: &'static str,
    about: &'static str,
    hours: u32,
    build: (&'static str, &'static str),
    topics: &'static [&'static str],
) -> CourseDef {
    CourseDef {
        id,
        title,
        about,
        hours,
        outcomes: &[],
        topics,
        build,
        lessons: none,
        project: None,
        reading: no_reading,
    }
}

/// Every stage, in order.
pub fn stages() -> Vec<StageDef> {
    vec![
        StageDef {
            id: "foundation",
            title: "Foundation",
            about: "How one machine works, from a bit to a tuned program. Everything after stands on this.",
            courses: vec![
                crate::bits::course(),
                planned(
                    "linux",
                    "Fluent Linux",
                    "The operating system every cluster runs, from the shell down to what a process and a container are.",
                    40,
                    (
                        "A container runtime",
                        "Namespaces, cgroups and a root filesystem, put together by hand until a process is isolated like Docker isolates it.",
                    ),
                    &[
                        "The shell as a language: pipes, redirection, job control",
                        "Files, permissions and what an inode is",
                        "Processes, signals and what the kernel schedules",
                        "System calls: the line between a program and the kernel",
                        "Virtual memory, page tables and the page cache",
                        "ssh, tmux and working on a machine far away",
                        "systemd, logs and services that stay up",
                        "Namespaces and cgroups: what a container is made of",
                        "Networking from the command line: addresses, routes, sockets",
                        "Reading /proc and /sys: asking the kernel what is going on",
                    ],
                ),
                planned(
                    "rust",
                    "Systems programming in Rust",
                    "Rust at the level where memory layout is yours to decide, with enough C to read the libraries underneath.",
                    60,
                    (
                        "An allocator, a thread pool and a lock-free queue",
                        "Three pieces every runtime has, each written, tested under a race detector and measured against the standard one.",
                    ),
                    &[
                        "Ownership and borrowing as a model of memory",
                        "The stack, the heap and what a value looks like in bytes",
                        "Traits, generics and what monomorphisation costs",
                        "Errors, panics and unwinding",
                        "Unsafe Rust and the rules it has to keep",
                        "Reading C: pointers, headers, the preprocessor, Makefiles",
                        "Calling C from Rust and Rust from C",
                        "Threads, mutexes and channels",
                        "Atomics and memory ordering",
                        "Async: what a future and an executor are",
                    ],
                ),
                planned(
                    "performance",
                    "Performance engineering",
                    "Measure first, then make a program fast for a reason you can name.",
                    50,
                    (
                        "Matrix multiply, from naive to near BLAS",
                        "One loop nest made faster in steps (loop order, blocking, SIMD, threads), every step measured and explained.",
                    ),
                    &[
                        "Measuring without fooling yourself",
                        "perf, counters and flame graphs",
                        "Cache-friendly data layouts",
                        "Loop order, blocking and tiling",
                        "Vectorisation: what the compiler does and what stops it",
                        "The roofline model: compute bound or memory bound",
                        "Memory bandwidth and why more cores stop helping",
                        "False sharing and other parallel surprises",
                        "Floating-point error and when it grows",
                        "Amdahl's and Gustafson's laws, with the algebra",
                    ],
                ),
            ],
        },
        StageDef {
            id: "data",
            title: "Data systems",
            about: "How the engines under your pipelines work inside. Useful at the current job from the first course.",
            courses: vec![
                planned(
                    "formats",
                    "File formats and memory layout",
                    "Why analytics is columnar, and what Parquet and Arrow put on disk and in memory.",
                    30,
                    (
                        "A columnar file reader",
                        "Read a real Parquet file by hand: footer, row groups, pages, dictionary and run-length encodings.",
                    ),
                    &[
                        "Rows against columns: the same table, two layouts",
                        "Encodings: dictionary, run-length, bit-packing, delta",
                        "Compression: what it costs and what it saves",
                        "Parquet from the footer up",
                        "Arrow: a layout made for the CPU",
                        "Statistics, zone maps and skipping data you do not need",
                        "Nested data: repetition and definition levels",
                    ],
                ),
                planned(
                    "query",
                    "Query execution",
                    "What happens between a SQL string and an answer.",
                    45,
                    (
                        "A small vectorised query engine",
                        "Scan, filter, project, hash join and aggregate over Arrow batches, checked against DataFusion on the same queries.",
                    ),
                    &[
                        "From SQL to a logical plan",
                        "The optimiser: pushdown, pruning, join order",
                        "Volcano against vectorised execution",
                        "Hash joins, sort-merge joins and when each wins",
                        "Aggregation and hash tables that fit the cache",
                        "Sorting more than fits in memory",
                        "Cost models and why estimates go wrong",
                        "Reading a query plan from a real engine",
                    ],
                ),
                planned(
                    "dataflow",
                    "Distributed dataflow",
                    "What Spark does with your job: stages, tasks, the shuffle, and where the time goes.",
                    45,
                    (
                        "A mini map-reduce with a real shuffle",
                        "A driver and workers over the network: partitioning, a sort-based shuffle, retry of a lost task, and a skewed join made to finish.",
                    ),
                    &[
                        "Partitions, tasks and stages",
                        "The shuffle: where the network and the disk enter",
                        "Narrow and wide dependencies",
                        "Skew, and four ways to deal with it",
                        "Memory: execution, storage, spills",
                        "Fault tolerance by lineage",
                        "Adaptive execution",
                        "Reading the Spark UI like a profiler",
                    ],
                ),
                planned(
                    "streaming",
                    "Streaming and logs",
                    "The log as the core of a data system, and computing on data that never ends.",
                    40,
                    (
                        "A log like Kafka's, and a stream processor on it",
                        "An append-only partitioned log with offsets and consumer groups, then windows and watermarks on top.",
                    ),
                    &[
                        "The log: append-only, ordered, replayable",
                        "Partitions, offsets and consumer groups",
                        "Replication and what an acknowledged write means",
                        "Event time, processing time and watermarks",
                        "Windows, late data and state",
                        "Exactly once: what it means and what it costs",
                        "Backpressure",
                    ],
                ),
                planned(
                    "lakehouse",
                    "Lakehouse tables",
                    "How Delta and Iceberg make a folder of files behave like a database table.",
                    30,
                    (
                        "A transaction log with time travel",
                        "Atomic commits on object storage, optimistic concurrency, snapshots, time travel and compaction.",
                    ),
                    &[
                        "The problem: files are not a table",
                        "The transaction log",
                        "Optimistic concurrency and conflicts",
                        "Snapshots and time travel",
                        "Compaction, clustering and data skipping",
                        "Schema evolution",
                        "Delta against Iceberg: the same idea, two designs",
                    ],
                ),
            ],
        },
        StageDef {
            id: "compute",
            title: "Compute at scale",
            about: "Many cores, many GPUs, many machines: training and serving models where one machine is not enough.",
            courses: vec![
                planned(
                    "parallel",
                    "Parallel programming",
                    "Shared memory and message passing: the two ways programs run on many cores and many machines.",
                    50,
                    (
                        "A heat solver with a scaling study",
                        "A stencil code on threads, then across machines with MPI, with strong- and weak-scaling curves you measured.",
                    ),
                    &[
                        "Races, and why they are hard to see",
                        "Data parallelism with Rayon and OpenMP",
                        "Work stealing",
                        "Message passing: ranks, sends, receives",
                        "Collectives: broadcast, reduce, scatter, gather",
                        "Domain decomposition and halo exchange",
                        "Deadlock and how to design it out",
                        "Strong and weak scaling, measured honestly",
                    ],
                ),
                planned(
                    "gpus",
                    "GPUs",
                    "What a GPU is, how a kernel runs on one, and how to find out why it is slow.",
                    50,
                    (
                        "CUDA kernels, profiled",
                        "Vector add to matrix multiply to a convolution: each written as a kernel, profiled, and compared with the library version.",
                    ),
                    &[
                        "Why a GPU: throughput against latency",
                        "Threads, blocks, grids and the hardware under them",
                        "GPU memory: global, shared, registers",
                        "Host and device: transfers and pinned memory",
                        "Writing and launching a kernel",
                        "Coalescing, occupancy and other reasons a kernel is slow",
                        "Profiling a GPU program",
                        "Mixed precision and tensor cores",
                        "More than one GPU in a machine",
                    ],
                ),
                planned(
                    "training",
                    "Distributed training",
                    "Training one model on many GPUs: what is split, what is synchronised, and what limits the speed-up.",
                    50,
                    (
                        "Data-parallel training, by hand and then with DDP",
                        "Gradient averaging written yourself over sockets, then the same model with PyTorch DDP, with a scaling curve and a profile.",
                    ),
                    &[
                        "Where the time goes in a training step",
                        "Data loading as the usual bottleneck",
                        "Data parallelism: averaging gradients",
                        "All-reduce and the network under it",
                        "DDP, FSDP and DeepSpeed: what each splits",
                        "Checkpoints, restarts and preemption",
                        "Mixed precision and gradient accumulation",
                        "Reading a scaling curve and finding the wall",
                    ],
                ),
                planned(
                    "serving",
                    "Inference serving",
                    "Serving a model to many users at once, as the systems that run large language models do.",
                    35,
                    (
                        "A batching inference server",
                        "Dynamic batching, a queue with deadlines, a key-value cache for generation, and a load test with latency percentiles.",
                    ),
                    &[
                        "Latency, throughput and the percentiles that matter",
                        "Batching: static, dynamic, continuous",
                        "The key-value cache in text generation",
                        "Quantisation and what it costs in quality",
                        "Queues, admission and backpressure",
                        "Autoscaling and cold starts",
                        "Load testing and capacity planning",
                    ],
                ),
            ],
        },
        StageDef {
            id: "infrastructure",
            title: "Infrastructure",
            about: "The cluster itself: who gets which machine, how machines talk, where data lives, and keeping it all running.",
            courses: vec![
                planned(
                    "schedulers",
                    "Schedulers: Slurm and Kubernetes",
                    "How a cluster decides who runs where, first as a user and then as the one who runs it.",
                    45,
                    (
                        "A cluster on your own laptops, and a backfill simulator",
                        "Slurm installed across real machines, with accounting and GPU scheduling; and your own simulator that reproduces its backfill decisions.",
                    ),
                    &[
                        "A job, a queue, a partition",
                        "Priority, fair share and backfill",
                        "Resources: cores, memory, GPUs, cgroups",
                        "Slurm from the inside: daemons and their state",
                        "Kubernetes: pods, the scheduler, the control loop",
                        "GPUs in Kubernetes",
                        "Batch on Kubernetes: Kueue and Volcano",
                        "Software stacks: modules, Spack, EasyBuild",
                        "Containers on a cluster: Apptainer",
                    ],
                ),
                planned(
                    "networks",
                    "Networks and interconnects",
                    "From an Ethernet frame to RDMA: why a training cluster's network is not an office network.",
                    40,
                    (
                        "A reliable transport over UDP, then RDMA",
                        "Your own sequencing, acknowledgement and congestion window; then the same transfer with RDMA verbs over software RoCE.",
                    ),
                    &[
                        "Frames, packets, segments: the layers with real bytes",
                        "TCP: reliability and congestion control",
                        "Where the kernel costs time: copies and interrupts",
                        "RDMA: bypassing the kernel",
                        "InfiniBand and RoCE",
                        "Topologies: fat tree, dragonfly, and why",
                        "Measuring a network: latency, bandwidth, jitter",
                    ],
                ),
                planned(
                    "storage",
                    "Storage systems",
                    "Disks, filesystems and the parallel filesystems that feed a cluster.",
                    35,
                    (
                        "A parallel filesystem, deployed and benchmarked",
                        "BeeGFS or Lustre on virtual machines: metadata and storage servers, striping, and a benchmark that finds its limits.",
                    ),
                    &[
                        "Disks and flash: what the device does",
                        "A filesystem on one machine",
                        "RAID and erasure coding",
                        "Parallel filesystems: metadata and data apart",
                        "Striping and I/O patterns",
                        "Object storage",
                        "Checkpoints and burst buffers",
                        "Benchmarking storage without lying",
                    ],
                ),
                planned(
                    "operations",
                    "Operating a cluster",
                    "Bringing machines from bare metal to a working cluster, and knowing when one is unwell.",
                    45,
                    (
                        "Provision, monitor, break, repair",
                        "Network-boot provisioning, configuration as code, Prometheus and Grafana, and a set of injected failures to find from the signals alone.",
                    ),
                    &[
                        "Booting over the network",
                        "Images and configuration as code",
                        "Metrics, logs and alerts",
                        "GPU health: errors, temperatures, throttling",
                        "Failure: what breaks, how often, how to tell",
                        "Upgrades without stopping the cluster",
                        "Security on a shared machine",
                        "Capacity, accounting and users",
                    ],
                ),
                planned(
                    "datacentre",
                    "Datacentre and hardware",
                    "The physical side: what is in a server, a rack and a hall, and working on it with your hands.",
                    30,
                    (
                        "Diagnose and repair your own machines",
                        "Open, inventory, flash and stress real hardware; then find planted faults from the management interface and the logs.",
                    ),
                    &[
                        "Inside a server: board, CPUs, memory, drives, cards",
                        "Inside a GPU server",
                        "Power: from the grid to the rail",
                        "Cooling: air, liquid, and what limits density",
                        "Racks, cabling and optics",
                        "Remote management: BMC, IPMI, Redfish",
                        "Firmware and burn-in",
                        "Reading hardware errors: memory, disks, GPUs",
                        "Working safely in a hall",
                    ],
                ),
            ],
        },
        StageDef {
            id: "horizon",
            title: "Horizon",
            about: "What is arriving in the machine rooms, and one system that ties the stages together.",
            courses: vec![
                planned(
                    "quantum",
                    "Quantum computing for infrastructure people",
                    "What a quantum computer computes, why simulating one needs a supercomputer, and how computing centres host them.",
                    25,
                    (
                        "A parallel statevector simulator",
                        "Gates applied to a vector of amplitudes, parallelised, until memory stops you: the doubling per qubit, measured.",
                    ),
                    &[
                        "A qubit, without mysticism",
                        "Gates and circuits",
                        "Entanglement and measurement",
                        "Simulating a quantum computer on a classical one",
                        "What quantum computers may be good for, and what not",
                        "Quantum hardware in a computing centre",
                    ],
                ),
                planned(
                    "capstone",
                    "Capstone",
                    "One system from stages two to four, built, measured and written up for people who hire.",
                    40,
                    (
                        "A data and training platform, end to end",
                        "Data lands in a lakehouse table, a job scheduler trains a model on it across machines, a server answers with it, and a dashboard shows it is healthy.",
                    ),
                    &[
                        "Design: the write-up before the code",
                        "The data path",
                        "The training path",
                        "The serving path",
                        "Operations: metrics, alerts, a failure drill",
                        "The report: what you measured and what you would change",
                    ],
                ),
            ],
        },
    ]
}

/// The course `id`, with the title of its stage.
pub fn course(id: &str) -> Option<(CourseDef, &'static str)> {
    stages().into_iter().find_map(|stage| {
        let title = stage.title;
        stage
            .courses
            .into_iter()
            .find(|c| c.id == id)
            .map(|c| (c, title))
    })
}
