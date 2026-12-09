//! Milestone 2: a job, the partitioner, and the whole job run in one
//! process, in memory.
//!
//! A job is a list of **splits**, each read by one map task, a **reduce
//! function**, and R, the number of reduce **partitions**. Functions are
//! named, not passed: a closure cannot cross a network, so the driver and
//! every worker hold the same [`Registry`], and a task names the functions
//! it runs. Hadoop does the same with the jar every node loads, and Spark
//! by serialising your closures and shipping the classes they need.
//!
//! [`run_local`] fixes what a job computes. Every later way of running a
//! job (through files in milestone 4, over the network in milestone 5,
//! with workers lost in milestone 6) must give the same [`Output`],
//! record for record and byte for byte.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::record::Record;
use crate::wire::TaskConf;

/// A map function: called once for each input record, it emits any
/// number of records, in order. An `Err` fails the task, and its text
/// says why.
pub type MapFn = fn(&Context, &Record, &mut dyn FnMut(Record)) -> Result<(), String>;

/// A reduce function: called once for each key of a partition, with the
/// key and its values, it emits any number of records, in order. It may
/// stop reading the values at any point. An `Err` fails the task.
///
/// A combiner is a reduce function too, run on the map side over the
/// records of one map task (see [`crate::map_side`]).
pub type ReduceFn = fn(
    &Context,
    &[u8],
    &mut dyn Iterator<Item = Vec<u8>>,
    &mut dyn FnMut(Record),
) -> Result<(), String>;

/// The 64-bit FNV-1a hash of `bytes`: start from 14 695 981 039 346 656 037
/// (`0xcbf2_9ce4_8422_2325`) and, for each byte, xor it into the hash and
/// multiply by 1 099 511 628 211 (`0x100_0000_01b3`), wrapping.
///
/// Spark SQL hashes with Murmur3; FNV-1a is shorter to write and spreads keys
/// as well for this purpose. What matters is that every process computes
/// the same hash for the same bytes.
pub fn hash(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

/// The partition of `key` among `partitions`: `hash(key) % partitions`.
///
/// # Panics
///
/// When `partitions` is 0, with a message that contains
/// `at least one partition`.
pub fn partition(key: &[u8], partitions: u32) -> u32 {
    assert!(partitions > 0, "there must be at least one partition");
    (hash(key) % u64::from(partitions)) as u32
}

/// What a task's functions may read besides their input: the budget,
/// the job's arguments and its broadcast side table.
///
/// Cloning a context is cheap: the arguments and the side table are
/// shared.
#[derive(Clone, Debug)]
pub struct Context {
    budget: u64,
    args: Arc<[(String, String)]>,
    /// The side table, sorted by key; rows of equal keys keep their order.
    pub(crate) side: Arc<[Record]>,
}

impl Context {
    /// The context of a task of the job `conf` describes.
    ///
    /// # Errors
    ///
    /// [`TaskError::Function`] when the side table does not fit the
    /// budget: the sum of its records' [`Record::size`] is over
    /// `conf.budget`. The text says `the broadcast table of N bytes is over
    /// the budget of B bytes`, with the two numbers.
    pub fn new(conf: &TaskConf) -> Result<Context, TaskError> {
        let size: u64 = conf.side.iter().map(Record::size).sum();
        if size > conf.budget {
            return Err(TaskError::Function(format!(
                "the broadcast table of {size} bytes is over the budget of {} bytes",
                conf.budget
            )));
        }
        let mut side = conf.side.clone();
        side.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(Context {
            budget: conf.budget,
            args: conf.args.clone().into(),
            side: side.into(),
        })
    }

    /// The bytes of memory the task may hold.
    pub fn budget(&self) -> u64 {
        self.budget
    }

    /// The value of the job's argument `name`; the first, if there are
    /// several.
    pub fn arg(&self, name: &str) -> Option<&str> {
        self.args
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value.as_str())
    }
}

/// The functions a driver and its workers know, by name. Map and reduce
/// functions have names of their own: a map function and a reduce
/// function may share a name.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    maps: BTreeMap<String, MapFn>,
    reduces: BTreeMap<String, ReduceFn>,
}

impl Registry {
    /// A registry with no functions.
    pub fn new() -> Registry {
        Registry::default()
    }

    /// Adds `function` as the map function `name`, in place of any that
    /// had the name.
    pub fn add_map(&mut self, name: &str, function: MapFn) {
        self.maps.insert(name.to_owned(), function);
    }

    /// Adds `function` as the reduce function `name`, in place of any that
    /// had the name.
    pub fn add_reduce(&mut self, name: &str, function: ReduceFn) {
        self.reduces.insert(name.to_owned(), function);
    }

    /// The map function `name`.
    ///
    /// # Errors
    ///
    /// [`JobError::UnknownFunction`] with the name.
    pub fn map(&self, name: &str) -> Result<MapFn, JobError> {
        self.maps
            .get(name)
            .copied()
            .ok_or_else(|| JobError::UnknownFunction(name.to_owned()))
    }

    /// The reduce function `name`.
    ///
    /// # Errors
    ///
    /// [`JobError::UnknownFunction`] with the name.
    pub fn reduce(&self, name: &str) -> Result<ReduceFn, JobError> {
        self.reduces
            .get(name)
            .copied()
            .ok_or_else(|| JobError::UnknownFunction(name.to_owned()))
    }
}

/// The input of one map task: its records, and the name of the map
/// function that reads them. Splits of one job may name different map
/// functions, which is how a join reads two tables (Hadoop's
/// `MultipleInputs`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Split {
    pub map: String,
    pub records: Vec<Record>,
}

/// A job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    /// One map task for each split, numbered from 0 in this order.
    pub splits: Vec<Split>,
    /// The name of the reduce function.
    pub reduce: String,
    /// The name of a reduce function to combine with on the map side, or
    /// none.
    pub combiner: Option<String>,
    /// R, the number of reduce partitions and of reduce tasks.
    pub partitions: u32,
    /// The bytes of memory one task may hold: the sort buffer of a map
    /// task, the blocks a reduce task keeps in memory, and whatever its
    /// functions choose to count against it (see [`Context::budget`]).
    pub budget: u64,
    /// Named arguments, which every function may read with
    /// [`Context::arg`].
    pub args: Vec<(String, String)>,
    /// A small table shipped with every task, which functions look up
    /// with `Context::side`.
    pub side: Vec<Record>,
}

impl Default for Job {
    /// No splits, the reduce function `identity`, no combiner, one
    /// partition, a budget of 64 MiB, no arguments and no side table.
    fn default() -> Job {
        Job {
            splits: Vec::new(),
            reduce: "identity".to_owned(),
            combiner: None,
            partitions: 1,
            budget: 64 << 20,
            args: Vec::new(),
            side: Vec::new(),
        }
    }
}

impl Job {
    /// Checks the job before any of it runs.
    ///
    /// # Errors
    ///
    /// [`JobError::BadJob`] when `partitions` is 0, and
    /// [`JobError::UnknownFunction`] when a split's map function, the
    /// reduce function or the combiner is not in `registry`.
    pub fn check(&self, registry: &Registry) -> Result<(), JobError> {
        if self.partitions == 0 {
            return Err(JobError::BadJob(
                "a job needs at least one partition".to_owned(),
            ));
        }
        for split in &self.splits {
            registry.map(&split.map)?;
        }
        registry.reduce(&self.reduce)?;
        if let Some(combiner) = &self.combiner {
            registry.reduce(combiner)?;
        }
        Ok(())
    }

    /// The settings every task of this job receives, for the run numbered
    /// `shuffle`.
    pub fn conf(&self, shuffle: u32) -> TaskConf {
        TaskConf {
            shuffle,
            partitions: self.partitions,
            budget: self.budget,
            args: self.args.clone(),
            side: self.side.clone(),
        }
    }
}

/// A task, named by its kind and its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TaskId {
    Map(u32),
    Reduce(u32),
}

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TaskId::Map(n) => write!(f, "map task {n}"),
            TaskId::Reduce(n) => write!(f, "reduce task {n}"),
        }
    }
}

/// Why one attempt of a task failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskError {
    /// A map, reduce or combine function returned this error, or the
    /// task's functions or context could not be set up.
    Function(String),
    /// A file could not be written or read.
    Io(String),
    /// A file or a block is not in the format it should be.
    Corrupt(String),
    /// Map task `map`'s block could not be fetched from `addr`.
    Fetch {
        map: u32,
        addr: String,
        reason: String,
    },
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TaskError::Function(why) | TaskError::Io(why) | TaskError::Corrupt(why) => {
                write!(f, "{why}")
            }
            TaskError::Fetch { map, addr, reason } => {
                write!(f, "the block of map task {map} at {addr}: {reason}")
            }
        }
    }
}

impl std::error::Error for TaskError {}

/// Why a job failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobError {
    /// The job cannot run as it is described.
    BadJob(String),
    /// No function of this name is in the registry.
    UnknownFunction(String),
    /// A task failed `attempts` times, and the last attempt for `reason`.
    TaskFailed {
        task: TaskId,
        attempts: u32,
        reason: String,
    },
    /// There is no worker left to run the job's tasks.
    NoWorkers,
    /// The driver itself could not do its part.
    Io(String),
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JobError::BadJob(why) => write!(f, "the job is not valid: {why}"),
            JobError::UnknownFunction(name) => write!(f, "no function is named {name:?}"),
            JobError::TaskFailed {
                task,
                attempts,
                reason,
            } => write!(f, "{task} failed {attempts} times; the last time: {reason}"),
            JobError::NoWorkers => write!(f, "there is no worker left"),
            JobError::Io(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for JobError {}

/// What a run of a job counted. None of it is part of the job's result:
/// two runs with the same [`Output::partitions`] may count differently.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    /// The sum of [`Record::size`] over the records of every split.
    pub input_bytes: u64,
    /// The bytes of shuffle output the reduce stage read: the sum of the
    /// map outputs' data files. [`run_local`] writes no files and counts
    /// what they would hold without a combiner: the sizes of the records
    /// the map functions emitted.
    pub shuffle_bytes: u64,
    /// The same bytes for each partition: `partition_bytes[r]` is the sum
    /// of every map output's block for partition r.
    pub partition_bytes: Vec<u64>,
    /// The sorted runs the map tasks spilled to disk, in all (0 when the
    /// workers do not report them, over the network).
    pub spills: u64,
    /// Map task attempts started, reruns and failures included.
    pub map_runs: u32,
    /// Reduce task attempts started, retries included.
    pub reduce_runs: u32,
    /// The time from the start of the job until all map outputs were
    /// first there.
    pub map_time: Duration,
    /// The time from then until the end of the job.
    pub reduce_time: Duration,
}

/// The result of a job.
#[derive(Clone, Debug, Default)]
pub struct Output {
    /// R lists: `partitions[r]` holds what the reduce function emitted for
    /// the keys of partition r, key after key in ascending order, each
    /// key's records in the order they were emitted.
    pub partitions: Vec<Vec<Record>>,
    pub stats: Stats,
}

impl Output {
    /// Every record of every partition, sorted (by key, then by value).
    pub fn rows(&self) -> Vec<Record> {
        let mut rows: Vec<Record> = self.partitions.iter().flatten().cloned().collect();
        rows.sort();
        rows
    }
}

/// Runs `job` in this process, in memory, with no files and no
/// combiner.
///
/// This is the definition of what a job computes:
///
/// 1. The map function of each split is called on each of its records, in
///    the order of the splits and of their records, with a [`Context`]
///    made from `job.conf(0)`.
/// 2. Each record emitted goes to partition `partition(key, R)`.
/// 3. In each partition the records are grouped by key. The keys go in
///    ascending order, and the values of one key in the order they were
///    emitted.
/// 4. The reduce function is called once for each key of the partition,
///    in that order, and what it emits is the partition's output.
///
/// The combiner is not used: a combiner must not change the result, and
/// this is the result. It measures no time: in its `Stats`, `map_time`
/// and `reduce_time` are zero.
///
/// # Errors
///
/// What [`Job::check`] finds, before any function runs. A function that
/// fails gives [`JobError::TaskFailed`] with its task (map task i for
/// split i, reduce task r for partition r), 1 attempt, and the function's
/// error as the reason. A context that cannot be made fails map task 0
/// the same way.
pub fn run_local(job: &Job, registry: &Registry) -> Result<Output, JobError> {
    job.check(registry)?;
    let failed = |task, error: TaskError| JobError::TaskFailed {
        task,
        attempts: 1,
        reason: error.to_string(),
    };
    let context = Context::new(&job.conf(0)).map_err(|e| failed(TaskId::Map(0), e))?;
    let r = job.partitions as usize;
    let mut stats = Stats {
        partition_bytes: vec![0; r],
        ..Stats::default()
    };
    let mut groups: Vec<BTreeMap<Vec<u8>, Vec<Vec<u8>>>> = vec![BTreeMap::new(); r];
    for (i, split) in job.splits.iter().enumerate() {
        let map = registry.map(&split.map)?;
        stats.map_runs += 1;
        for record in &split.records {
            stats.input_bytes += record.size();
            map(&context, record, &mut |out| {
                let p = partition(&out.key, job.partitions) as usize;
                stats.partition_bytes[p] += out.size();
                groups[p].entry(out.key).or_default().push(out.value);
            })
            .map_err(|e| failed(TaskId::Map(i as u32), TaskError::Function(e)))?;
        }
    }
    stats.shuffle_bytes = stats.partition_bytes.iter().sum();

    let reduce = registry.reduce(&job.reduce)?;
    let mut partitions = Vec::with_capacity(r);
    for (p, group) in groups.into_iter().enumerate() {
        stats.reduce_runs += 1;
        let mut out = Vec::new();
        for (key, values) in group {
            reduce(&context, &key, &mut values.into_iter(), &mut |record| {
                out.push(record)
            })
            .map_err(|e| failed(TaskId::Reduce(p as u32), TaskError::Function(e)))?;
        }
        partitions.push(out);
    }
    Ok(Output { partitions, stats })
}
