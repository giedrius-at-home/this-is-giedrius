//! Milestone 1: the messages between the driver and the workers, and
//! how each is framed on a TCP connection.
//!
//! # Frames
//!
//! A message travels as one **frame**: its body's length as a `u32`,
//! big-endian, and then the body. The body is one byte that names the
//! message, the tag, and then the message's fields in the order the table
//! below gives. A body is never empty and never longer than
//! [`MAX_FRAME`]; a reader checks the length before it reads the body.
//!
//! # Fields
//!
//! | field | bytes |
//! |---|---|
//! | `u8`, `u32`, `u64` | 1, 4 or 8 bytes, big-endian |
//! | bytes | a `u32` length, then the bytes |
//! | string | the same, and the bytes must be UTF-8 |
//! | record | its key as bytes, then its value as bytes: the layout of [`crate::record`] |
//! | list of T | a `u32` count, then each T |
//! | option of T | a `u8`: 0 for none, or 1 and then the T |
//! | pair | the first, then the second |
//!
//! # Messages
//!
//! | tag | message | from → to | fields |
//! |---|---|---|---|
//! | 1 | [`Message::Register`] | worker → driver | addr: string |
//! | 2 | [`Message::Registered`] | driver → worker | worker: u32 |
//! | 3 | [`Message::RunMap`] | driver → worker | a [`MapTask`] |
//! | 4 | [`Message::MapDone`] | worker → driver | sizes: list of u64 |
//! | 5 | [`Message::RunReduce`] | driver → worker | a [`ReduceTask`] |
//! | 6 | [`Message::ReduceDone`] | worker → driver | records: list of record |
//! | 7 | [`Message::FetchFailed`] | worker → driver | map: u32, addr: string, reason: string |
//! | 8 | [`Message::TaskFailed`] | worker → driver | reason: string |
//! | 9 | [`Message::Fetch`] | worker → worker | shuffle: u32, map: u32, partition: u32 |
//! | 10 | [`Message::Block`] | worker → worker | bytes: bytes |
//! | 11 | [`Message::NoBlock`] | worker → worker | reason: string |
//!
//! The structures inside them, field after field:
//!
//! - [`TaskConf`]: shuffle u32, partitions u32, budget u64, args: list of
//!   pairs of strings, side: list of records.
//! - [`MapTask`]: conf, map u32, the split (its map function's name as a
//!   string, then its records as a list of records), combiner: option of
//!   string.
//! - [`ReduceTask`]: conf, partition u32, reduce: string, blocks: list of
//!   [`BlockLocation`] (map u32, then addr string), deadline_ms u64.
//!
//! So `Registered { worker: 7 }` is the frame `00 00 00 05 02 00 00 00 07`.
//!
//! # Conversations
//!
//! Every conversation is a request and one answer on a connection of its
//! own. A worker registers by sending `Register` to the driver and
//! reading `Registered`. The driver runs a task by connecting to the
//! worker, sending `RunMap` and reading `MapDone` or `TaskFailed`, or
//! sending `RunReduce` and reading `ReduceDone`, `FetchFailed` or
//! `TaskFailed`. A reduce task fetches a block by connecting to the
//! worker that holds it, sending `Fetch` and reading `Block` or
//! `NoBlock`. A worker answers any other request (a message that is not
//! `RunMap`, `RunReduce` or `Fetch`) with `TaskFailed`.

use std::io::{Read, Write};

use crate::job::Split;
use crate::record::{MAX_FRAME, Record, WireError};

/// The settings of a job that every task of it receives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskConf {
    /// The number the driver gave this run of the job. Map outputs are
    /// named by it, so that two jobs on one worker do not mix.
    pub shuffle: u32,
    /// R, the number of reduce partitions.
    pub partitions: u32,
    /// The bytes of memory a task may hold (see [`crate::Job::budget`]).
    pub budget: u64,
    /// The job's named arguments, which its functions may read.
    pub args: Vec<(String, String)>,
    /// The small table shipped with every task: the broadcast side.
    pub side: Vec<Record>,
}

/// One map task: the split it reads, and what to do with its output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapTask {
    pub conf: TaskConf,
    /// The task's number, which is the index of its split in the job.
    pub map: u32,
    pub split: Split,
    /// The name of the reduce function to combine with on the map side.
    pub combiner: Option<String>,
}

/// Where one block of a reduce task's partition is: map task `map`'s
/// output, on the worker that serves blocks at `addr`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockLocation {
    pub map: u32,
    pub addr: String,
}

/// One reduce task: its partition, its function, and where its blocks
/// are, in the order of their map tasks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReduceTask {
    pub conf: TaskConf,
    pub partition: u32,
    pub reduce: String,
    pub blocks: Vec<BlockLocation>,
    /// How long a fetch may wait for its block, in milliseconds.
    pub deadline_ms: u64,
}

/// A message between the driver and a worker, or between two workers.
/// The table in the module's documentation gives each one's tag and the
/// order of its fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A worker tells the driver the address its server listens on.
    Register { addr: String },
    /// The driver's answer: the worker's number.
    Registered { worker: u32 },
    /// Run this map task.
    RunMap(MapTask),
    /// The map task is done, and its output is on the worker's disk:
    /// `sizes[r]` is the length in bytes of its block for partition r.
    MapDone { sizes: Vec<u64> },
    /// Run this reduce task.
    RunReduce(ReduceTask),
    /// The reduce task is done, and these are the records its function
    /// emitted, in order.
    ReduceDone { records: Vec<Record> },
    /// The reduce task could not fetch map task `map`'s block from the
    /// worker at `addr`.
    FetchFailed {
        map: u32,
        addr: String,
        reason: String,
    },
    /// The task failed for any other reason: a function returned an error,
    /// a file could not be written.
    TaskFailed { reason: String },
    /// Send the block of `partition` from map task `map`'s output of
    /// shuffle `shuffle`.
    Fetch {
        shuffle: u32,
        map: u32,
        partition: u32,
    },
    /// The block that was asked for.
    Block { bytes: Vec<u8> },
    /// The block that was asked for is not here.
    NoBlock { reason: String },
}

/// Writes `message` to `out` as one frame, and flushes.
///
/// # Errors
///
/// [`WireError::Oversized`] when the body would be longer than
/// [`MAX_FRAME`], before anything is written; [`WireError::Io`] when `out`
/// fails.
pub fn write_message<W: Write + ?Sized>(out: &mut W, message: &Message) -> Result<(), WireError> {
    todo!()
}

/// Reads one frame from `input` and decodes its message.
///
/// # Errors
///
/// - [`WireError::Closed`] when the stream ends before the frame's first
///   byte;
/// - [`WireError::Truncated`] when it ends inside the frame;
/// - [`WireError::Oversized`] when the length is over [`MAX_FRAME`],
///   checked before the body is read;
/// - [`WireError::Malformed`] when the body is empty, has a tag that is
///   not in the table, has a field that runs past its end or a string that
///   is not UTF-8 or an option byte that is neither 0 nor 1, or has bytes
///   left over after the message;
/// - [`WireError::Io`] when `input` fails.
pub fn read_message<R: Read + ?Sized>(input: &mut R) -> Result<Message, WireError> {
    todo!()
}
