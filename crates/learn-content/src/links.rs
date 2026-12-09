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
