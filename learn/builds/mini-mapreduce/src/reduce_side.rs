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
    todo!()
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
    todo!()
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
    // Yours to choose: the directory, the name, the budget, the bytes in
    // memory, and each block, in memory or the path of its file.
}

impl Fetched {
    /// No blocks yet, for a task that may hold `budget` bytes and writes
    /// its files in `dir` with names that begin with `name`.
    pub fn new(dir: &Path, name: &str, budget: u64) -> Fetched {
        todo!()
    }

    /// Adds the next block, to memory or to disk.
    ///
    /// # Errors
    ///
    /// [`TaskError::Io`] when the file cannot be written.
    pub fn add(&mut self, block: Vec<u8>) -> Result<(), TaskError> {
        todo!()
    }

    /// The bytes of the blocks kept in memory.
    pub fn in_memory(&self) -> u64 {
        todo!()
    }

    /// How many blocks went to disk.
    pub fn on_disk(&self) -> usize {
        todo!()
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
        todo!()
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
    todo!()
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
    todo!()
}
