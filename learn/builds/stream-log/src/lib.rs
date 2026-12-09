//! A log like Kafka's, and a stream processor on it.
//!
//! The first half is the log: records in batches with a checksum,
//! segments with a sparse index, recovery from a torn tail, topics of
//! partitions with retention and compaction, and consumer groups that
//! keep their offsets in a log of their own. The second half reads it:
//! event-time windows with a watermark, and a job that writes its state
//! and its input offsets together, so that its totals are exact after a
//! crash.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`record`]: records, batches, their bytes and their checksum.
//! 2. [`storage`] and [`log`]: files behind a trait, and a segmented log
//!    with a sparse index.
//! 3. [`log`] again: recovery after a torn or damaged tail, and the
//!    flush policy.
//! 4. [`topic`]: partitions chosen by Kafka's hash of the key, retention
//!    and compaction.
//! 5. [`group`]: consumer groups, committed offsets and rebalances.
//! 6. [`windows`]: tumbling windows in event time, with a watermark.
//! 7. [`job`]: checkpoints, and a sink that sees every result once.
//!
//! # No network
//!
//! Kafka is a server: producers and consumers reach the broker over TCP.
//! This crate leaves the broker's protocol out and is a library, called
//! in the same process. The protocol is the part of Kafka that teaches
//! least about a log (a framed request and a reply, which the course's
//! map-reduce build already wrote), and leaving it out keeps every test
//! a plain function call whose every step is in your hands.
//!
//! # Time is a value
//!
//! Nothing in the library reads a clock. A record carries its own
//! timestamp, and every rule that depends on the time (retention by age,
//! the end of a tombstone) is given the time as an argument. So a test
//! can say "a week later" without waiting a week.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`). Files and bytes are all the
//! standard library offers safely, and nothing here needs more.

// A parameter of a `todo!()` body is unused until you write the body, and
// so are the imports the bodies will need. Delete these lines when the
// last `todo!` is gone.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod error;
pub mod group;
pub mod job;
pub mod log;
pub mod record;
pub mod storage;
pub mod topic;
pub mod windows;

pub use error::Error;
pub use group::{Group, Message, OffsetReset, assign_range};
pub use job::{Job, JobConfig, Sink};
pub use log::{Flush, Log, LogConfig, Recovery, index_path, log_path};
pub use record::{
    Batch, DecodeError, HEADER_LEN, Header, MAGIC, MAX_BATCH_BYTES, RECORD_OVERHEAD, Record, crc32c,
};
pub use storage::{Disk, Storage};
pub use topic::{Topic, TopicConfig, murmur2, partition_for};
pub use windows::{WindowResult, Windows, run_windows, window_of};
