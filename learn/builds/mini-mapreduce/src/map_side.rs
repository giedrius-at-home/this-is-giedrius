//! Milestone 3: the map side of a sort-based shuffle.
//!
//! A map task runs its map function over its split and leaves its
//! output on the worker's disk as **one data file and one index file**,
//! the way Spark's sort shuffle does (the lesson *The shuffle*):
//!
//! - `shuffle_S_M_0.data` holds the task's records sorted by partition,
//!   and within a partition by key, each in the layout of
//!   [`crate::record`]. The run of one partition is its **block**.
//! - `shuffle_S_M_0.index` holds R + 1 offsets into the data file, each a
//!   `u64`, big-endian: 0 first, then the end of each block. Block r runs
//!   from offset r to offset r + 1, so an empty block is two equal
//!   offsets, and the last offset is the length of the data file.
//!
//! S is the shuffle number of the job's run and M the map task's number.
//!
//! # Memory, and spills
//!
//! The emitted records are kept in a buffer, which may hold at most the
//! task's budget, counted as the sum of [`crate::Record::size`]. Before a
//! record goes in, if the buffer is not empty and the record would take
//! it over the budget, the buffer is **spilled**: sorted by partition and
//! key, combined if there is a combiner, and written to a spill file in
//! the same directory as a sorted run. A record larger than the whole
//! budget is buffered alone, and spilled before the next.
//!
//! A spill file holds its records one after the other, each after its
//! partition as a `u32`, big-endian. When the input ends, the task merges
//! its spill files and what is left in the buffer, the buffer last, into
//! the data file, and deletes the spill files. Without spills the buffer
//! is written straight to the data file.
//!
//! # Order
//!
//! Every sort here is **stable**, and the merge takes, among equal keys
//! of one partition, the run that was spilled first. So within a block,
//! records of equal keys keep the order the map function emitted them
//! in, and the data file is the same, byte for byte, whatever the budget
//! was and however many times the task spilled. That is what lets every
//! way of running a job give the output of [`crate::run_local`].
//!
//! # The combiner
//!
//! With a combiner, each spilled run passes through it, and so does the
//! data file: every group of equal keys of a partition, gathered from all
//! the runs in the order above, is handed to the combiner once, and what
//! it emits is written in place of the group. So a data file holds each
//! key at most once per partition when the combiner emits one record. A
//! combiner must emit records with the key of the group it was given: a
//! record with another key would land in the wrong place of the sort.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::job::{Context, ReduceFn, Registry, TaskError, partition};
use crate::record::{Record, read_record, write_record};
use crate::wire::MapTask;

/// The path of map task `map`'s data file for shuffle `shuffle` in `dir`:
/// `dir/shuffle_{shuffle}_{map}_0.data`.
pub fn data_file(dir: &Path, shuffle: u32, map: u32) -> PathBuf {
    todo!()
}

/// The path of the same task's index file:
/// `dir/shuffle_{shuffle}_{map}_0.index`.
pub fn index_file(dir: &Path, shuffle: u32, map: u32) -> PathBuf {
    todo!()
}

/// What a map task left on disk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapOutput {
    /// R numbers: the length in bytes of each block of the data file.
    pub sizes: Vec<u64>,
    /// How many sorted runs the task spilled to disk.
    pub spills: u32,
    /// How many records the data file holds.
    pub records: u64,
}

/// Runs map task `task` and writes its data file and index file in
/// `dir`, which must exist. Any files of the same shuffle and map task
/// are replaced; when the task returns, the directory holds no spill file
/// of it.
///
/// # Errors
///
/// [`TaskError::Function`] when the context cannot be made, a function
/// is not in `registry`, the map function or the combiner fails, or the
/// combiner emits a record with another key than its group's (the text
/// then says `the combiner changed the key`); [`TaskError::Io`] when a file
/// cannot be written.
pub fn run_map_task(
    dir: &Path,
    task: &MapTask,
    registry: &Registry,
) -> Result<MapOutput, TaskError> {
    todo!()
}
