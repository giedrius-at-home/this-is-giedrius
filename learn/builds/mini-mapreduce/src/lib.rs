//! A small map-reduce with a real shuffle: a driver and workers that
//! talk over TCP, map tasks that sort and spill their output to one data
//! file and one index on local disk, reduce tasks that fetch their blocks
//! from the other workers and merge them, and a driver that runs a lost
//! worker's map tasks again elsewhere.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`record`] and [`wire`]: records, and the framed messages between
//!    the driver and the workers.
//! 2. [`job`] and [`jobs`]: a job, the partitioner, the registry of
//!    functions, and [`run_local`], the job in memory, which every later
//!    milestone must reproduce exactly.
//! 3. [`map_side`]: a map task's sorted runs, its spills, its data file
//!    and its index.
//! 4. [`reduce_side`]: blocks read and merged with a heap, and
//!    [`run_staged`], the job through files in one process.
//! 5. [`net`]: workers and a driver on the network.
//! 6. [`net`] again: a lost worker, and its map tasks run again.
//! 7. [`skew`]: a join with a skewed key, broadcast and salted.
//!
//! # One result, and how exactly it is fixed
//!
//! A job's output is fixed to the byte, so that every way of running it
//! can be compared with `==`: the partition of a key is the FNV-1a hash
//! of its bytes modulo R, the keys of a partition are reduced in
//! ascending byte order, and the values of a key arrive in the order the
//! map functions emitted them, split after split. Every sort and every
//! merge in the crate is stable for that reason; [`map_side`] and
//! [`reduce_side`] say how.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`). Threads, sockets and files are all
//! the standard library offers safely, and nothing here needs more.

// A parameter of a `todo!()` body is unused until you write the body, and
// so are the imports the bodies will need. Delete these lines when the
// last `todo!` is gone.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod job;
pub mod jobs;
pub mod map_side;
pub mod net;
pub mod record;
pub mod reduce_side;
pub mod skew;
pub mod wire;

pub use job::{
    Context, Job, JobError, MapFn, Output, ReduceFn, Registry, Split, Stats, TaskError, TaskId,
    hash, partition, run_local,
};
pub use map_side::{MapOutput, data_file, index_file, run_map_task};
pub use net::{Driver, DriverConfig, Event, WorkerConfig, WorkerHandle, start_worker};
pub use record::{MAX_FRAME, Record, WireError, read_record, write_record};
pub use reduce_side::{Fetched, merge_reduce, read_block, run_reduce_task, run_staged};
pub use wire::{
    BlockLocation, MapTask, Message, ReduceTask, TaskConf, read_message, write_message,
};
