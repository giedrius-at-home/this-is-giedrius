//! Milestone 4: the reduce side of the shuffle, and a whole job run
//! through files in one process.
//!
//! A reduce task owns one partition r. Its input is spread over every
//! map output, one block in each data file (the lesson *The shuffle*:
//! M blocks for a task, M × R for the stage). It reads block r of each,
//! each already sorted by key, and **merges** them with a heap, so that
//! the keys come out in order without the partition ever being sorted or
//! held whole. Each key is handed to the reduce function with an
//! iterator over its values, which reads them from the blocks as the
//! function asks for them.
//!
//! Among equal keys the merge takes the block that comes first in the
//! task's list, which is the order of the map tasks. So the values of a
//! key reach the reduce function in the order of [`crate::run_local`].

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fs::{self, File};
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::job::{Context, Job, JobError, Output, ReduceFn, Registry, Stats, TaskError, TaskId};
use crate::map_side::{data_file, index_file, run_map_task};
use crate::record::{Record, read_record};
use crate::wire::{BlockLocation, MapTask, ReduceTask};

/// Reads the block of `partition` from map task `map`'s output of
/// shuffle `shuffle` in `dir`: the bytes between the index's offsets
/// `partition` and `partition + 1`, and only those.
///
/// # Errors
///
/// [`TaskError::Io`] when a file cannot be read, and
/// [`TaskError::Corrupt`] when the index is not a whole number of
/// offsets, when the partition is not one it has, or when its offsets
/// go backwards or past the end of the data file.
pub fn read_block(
    dir: &Path,
    shuffle: u32,
    map: u32,
    partition: u32,
) -> Result<Vec<u8>, TaskError> {
    let io = |e: std::io::Error| TaskError::Io(e.to_string());
    let index = fs::read(index_file(dir, shuffle, map)).map_err(io)?;
    if index.len() % 8 != 0 || index.len() < 16 {
        return Err(TaskError::Corrupt(format!(
            "an index of {} bytes is not a list of offsets",
            index.len()
        )));
    }
    let partitions = index.len() / 8 - 1;
    let p = partition as usize;
    if p >= partitions {
        return Err(TaskError::Corrupt(format!(
            "partition {partition} is not one of the {partitions} of map task {map}"
        )));
    }
    let offset =
        |i: usize| u64::from_be_bytes(index[i * 8..i * 8 + 8].try_into().expect("8 bytes"));
    let (start, end) = (offset(p), offset(p + 1));
    let mut data = File::open(data_file(dir, shuffle, map)).map_err(io)?;
    let len = data.metadata().map_err(io)?.len();
    if start > end || end > len {
        return Err(TaskError::Corrupt(format!(
            "block {partition} of map task {map} runs from {start} to {end} in a file of {len} bytes"
        )));
    }
    data.seek(SeekFrom::Start(start)).map_err(io)?;
    let mut block = vec![0; (end - start) as usize];
    data.read_exact(&mut block).map_err(io)?;
    Ok(block)
}

/// Merges `blocks`, each a run of records sorted by key, and calls
/// `reduce` once for each key, in ascending order, with an iterator over
/// its values. Among equal keys, the values of an earlier block come
/// first, and within a block they keep their order. What `reduce` emits
/// goes to `emit`.
///
/// The blocks are read as the merge goes, not before: at any moment the
/// merge holds the next record of each block and what its readers
/// buffer, never a whole block. `reduce` may stop reading its values at
/// any point; the rest of that key's values are then skipped.
///
/// # Errors
///
/// [`TaskError::Function`] when `reduce` fails. [`TaskError::Corrupt`]
/// when a block cannot be read as records, or holds a key smaller than
/// the key before it; this is found as the merge reaches it, so `reduce`
/// may have been called for earlier keys, but the task fails all the
/// same.
pub fn merge_reduce(
    blocks: Vec<Box<dyn Read + Send>>,
    reduce: ReduceFn,
    context: &Context,
    emit: &mut dyn FnMut(Record),
) -> Result<(), TaskError> {
    let mut merge = Merge {
        blocks: blocks.into_iter().map(BufReader::new).collect(),
        last: Vec::new(),
        heap: BinaryHeap::new(),
        error: None,
    };
    merge.last = vec![None; merge.blocks.len()];
    for b in 0..merge.blocks.len() {
        merge.advance(b);
    }
    while let Some(Reverse((key, _, _))) = merge.heap.peek() {
        let key = key.clone();
        let mut values = Values {
            merge: &mut merge,
            key: &key,
        };
        let result = reduce(context, &key, &mut values, emit);
        // Skip what the function did not read.
        values.by_ref().for_each(drop);
        result.map_err(TaskError::Function)?;
        if let Some(error) = merge.error.take() {
            return Err(error);
        }
    }
    match merge.error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// The state of a merge: the blocks, the last key read from each, and
/// the heap of their next records.
struct Merge {
    blocks: Vec<BufReader<Box<dyn Read + Send>>>,
    last: Vec<Option<Vec<u8>>>,
    heap: BinaryHeap<Reverse<Head>>,
    error: Option<TaskError>,
}

/// The next record of a block: its key, the block's place in the list
/// and its value. Ordered by key and then by block.
type Head = (Vec<u8>, usize, Vec<u8>);

impl Merge {
    /// Reads the next record of block `b` into the heap. An error is kept
    /// for later, and ends the block.
    fn advance(&mut self, b: usize) {
        if self.error.is_some() {
            return;
        }
        match read_record(&mut self.blocks[b]) {
            Ok(None) => {}
            Ok(Some(record)) => {
                if self.last[b].as_ref().is_some_and(|last| record.key < *last) {
                    self.error = Some(TaskError::Corrupt(format!(
                        "block {b} is not sorted: {:?} comes after {:?}",
                        String::from_utf8_lossy(&record.key),
                        String::from_utf8_lossy(self.last[b].as_deref().unwrap_or_default())
                    )));
                    return;
                }
                self.last[b] = Some(record.key.clone());
                self.heap.push(Reverse((record.key, b, record.value)));
            }
            Err(error) => self.error = Some(TaskError::Corrupt(format!("block {b}: {error}"))),
        }
    }
}

/// The values of one key, read from the merge as they are asked for.
struct Values<'a> {
    merge: &'a mut Merge,
    key: &'a [u8],
}

impl Iterator for Values<'_> {
    type Item = Vec<u8>;

    fn next(&mut self) -> Option<Vec<u8>> {
        match self.merge.heap.peek() {
            Some(Reverse((key, _, _))) if key == self.key => {}
            _ => return None,
        }
        let Reverse((_, b, value)) = self.merge.heap.pop().expect("just looked");
        self.merge.advance(b);
        Some(value)
    }
}

/// The blocks a reduce task has fetched, kept in memory while they fit
/// its budget and written to disk when they do not.
///
/// A block goes to memory if the bytes already in memory and the block
/// together are at most the budget; otherwise it is written to a file of
/// its own in the directory, named after `name` and its place in the
/// list. So memory never holds more than the budget, whatever the size of
/// the partition.
///
/// Dropping it removes the files of the blocks it has not handed out as
/// readers, so that a task that fails leaves nothing behind.
#[derive(Debug)]
pub struct Fetched {
    dir: PathBuf,
    name: String,
    budget: u64,
    in_memory: u64,
    blocks: Vec<Held>,
}

#[derive(Debug)]
enum Held {
    Memory(Vec<u8>),
    Disk(PathBuf),
}

impl Fetched {
    /// No blocks yet, for a task that may hold `budget` bytes and writes
    /// its files in `dir` with names that begin with `name`.
    pub fn new(dir: &Path, name: &str, budget: u64) -> Fetched {
        Fetched {
            dir: dir.to_owned(),
            name: name.to_owned(),
            budget,
            in_memory: 0,
            blocks: Vec::new(),
        }
    }

    /// Adds the next block, to memory or to disk.
    ///
    /// # Errors
    ///
    /// [`TaskError::Io`] when the file cannot be written.
    pub fn add(&mut self, block: Vec<u8>) -> Result<(), TaskError> {
        let len = block.len() as u64;
        if self.in_memory + len <= self.budget {
            self.in_memory += len;
            self.blocks.push(Held::Memory(block));
        } else {
            let path = self
                .dir
                .join(format!("{}_{}", self.name, self.blocks.len()));
            fs::write(&path, block).map_err(|e| TaskError::Io(e.to_string()))?;
            self.blocks.push(Held::Disk(path));
        }
        Ok(())
    }

    /// The bytes of the blocks kept in memory.
    pub fn in_memory(&self) -> u64 {
        self.in_memory
    }

    /// How many blocks went to disk.
    pub fn on_disk(&self) -> usize {
        self.blocks
            .iter()
            .filter(|b| matches!(b, Held::Disk(_)))
            .count()
    }

    /// A reader for each block, in the order they were added. The files
    /// on disk are deleted as soon as they are open: on Unix an open file
    /// stays readable after it is removed, and its space is freed when the
    /// reader is dropped. So nothing is left behind, whatever happens to
    /// the task.
    ///
    /// # Errors
    ///
    /// [`TaskError::Io`] when a file cannot be opened.
    pub fn into_readers(mut self) -> Result<Vec<Box<dyn Read + Send>>, TaskError> {
        let mut readers: Vec<Box<dyn Read + Send>> = Vec::new();
        let mut error = None;
        for held in self.blocks.drain(..) {
            match held {
                Held::Memory(bytes) => readers.push(Box::new(Cursor::new(bytes))),
                Held::Disk(path) => {
                    match File::open(&path) {
                        Ok(file) => readers.push(Box::new(file)),
                        Err(e) => error = error.or(Some(TaskError::Io(e.to_string()))),
                    }
                    let _ = fs::remove_file(&path);
                }
            }
        }
        match error {
            Some(error) => Err(error),
            None => Ok(readers),
        }
    }
}

impl Drop for Fetched {
    /// Blocks that were never read are removed from the disk.
    fn drop(&mut self) {
        for held in &self.blocks {
            if let Held::Disk(path) = held {
                let _ = fs::remove_file(path);
            }
        }
    }
}

/// Runs reduce task `task`: fetches its blocks with `fetch`, in the
/// order of `task.blocks`, into a [`Fetched`] in `dir` (with names that
/// begin with `fetch_S_R`, for shuffle S and partition R), merges them
/// with [`merge_reduce`] and answers what the reduce function emitted.
///
/// # Errors
///
/// [`TaskError::Function`] when the context cannot be made or the
/// function is not in `registry`, and whatever `fetch`, the files or
/// [`merge_reduce`] return.
pub fn run_reduce_task(
    dir: &Path,
    task: &ReduceTask,
    registry: &Registry,
    fetch: &mut dyn FnMut(&BlockLocation) -> Result<Vec<u8>, TaskError>,
) -> Result<Vec<Record>, TaskError> {
    let context = Context::new(&task.conf)?;
    let reduce = registry
        .reduce(&task.reduce)
        .map_err(|e| TaskError::Function(e.to_string()))?;
    let name = format!("fetch_{}_{}", task.conf.shuffle, task.partition);
    let mut fetched = Fetched::new(dir, &name, task.conf.budget);
    for location in &task.blocks {
        fetched.add(fetch(location)?)?;
    }
    let mut out = Vec::new();
    merge_reduce(fetched.into_readers()?, reduce, &context, &mut |r| {
        out.push(r)
    })?;
    Ok(out)
}

/// Runs `job` in this process through files in `dir`, which must exist:
/// every map task in turn with [`run_map_task`], as shuffle 0, then every
/// reduce task in turn with [`run_reduce_task`], each reading its blocks
/// with [`read_block`]. A reduce task is given only the blocks that are
/// not empty, in the order of their map tasks.
///
/// The output is equal to [`crate::run_local`]'s, and so is
/// `stats.partition_bytes` when there is no combiner. The data and index
/// files stay in `dir`; nothing else does.
///
/// # Errors
///
/// What [`crate::Job::check`] finds, before any task runs, and
/// [`JobError::TaskFailed`] with 1 attempt when a task fails.
pub fn run_staged(job: &Job, registry: &Registry, dir: &Path) -> Result<Output, JobError> {
    job.check(registry)?;
    let failed = |task, error: TaskError| JobError::TaskFailed {
        task,
        attempts: 1,
        reason: error.to_string(),
    };
    let started = Instant::now();
    let conf = job.conf(0);
    let r = job.partitions as usize;
    let mut stats = Stats {
        partition_bytes: vec![0; r],
        ..Stats::default()
    };
    let mut sizes = Vec::with_capacity(job.splits.len());
    for (i, split) in job.splits.iter().enumerate() {
        stats.input_bytes += split.records.iter().map(Record::size).sum::<u64>();
        let task = MapTask {
            conf: conf.clone(),
            map: i as u32,
            split: split.clone(),
            combiner: job.combiner.clone(),
        };
        stats.map_runs += 1;
        let output =
            run_map_task(dir, &task, registry).map_err(|e| failed(TaskId::Map(i as u32), e))?;
        stats.spills += u64::from(output.spills);
        for (p, size) in output.sizes.iter().enumerate() {
            stats.partition_bytes[p] += size;
        }
        sizes.push(output.sizes);
    }
    stats.shuffle_bytes = stats.partition_bytes.iter().sum();
    stats.map_time = started.elapsed();

    let mut partitions = Vec::with_capacity(r);
    for p in 0..job.partitions {
        let blocks = sizes
            .iter()
            .enumerate()
            .filter(|(_, sizes)| sizes[p as usize] > 0)
            .map(|(m, _)| BlockLocation {
                map: m as u32,
                addr: String::new(),
            })
            .collect();
        let task = ReduceTask {
            conf: conf.clone(),
            partition: p,
            reduce: job.reduce.clone(),
            blocks,
            deadline_ms: 0,
        };
        stats.reduce_runs += 1;
        let out = run_reduce_task(dir, &task, registry, &mut |location| {
            read_block(dir, 0, location.map, p)
        })
        .map_err(|e| failed(TaskId::Reduce(p), e))?;
        partitions.push(out);
    }
    stats.reduce_time = started.elapsed() - stats.map_time;
    Ok(Output { partitions, stats })
}
