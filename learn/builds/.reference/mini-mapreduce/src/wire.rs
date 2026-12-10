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
use crate::record::{MAX_FRAME, Record, WireError, read_or_end};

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
    let mut body = Body(vec![0; 4]);
    body.message(message);
    let mut frame = body.0;
    let len = frame.len() - 4;
    if len > MAX_FRAME {
        return Err(WireError::Oversized {
            len: len as u64,
            max: MAX_FRAME as u64,
        });
    }
    frame[..4].copy_from_slice(&(len as u32).to_be_bytes());
    out.write_all(&frame)?;
    out.flush()?;
    Ok(())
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
    let mut length = [0; 4];
    if !read_or_end(input, &mut length)? {
        return Err(WireError::Closed);
    }
    let len = u32::from_be_bytes(length) as usize;
    if len > MAX_FRAME {
        return Err(WireError::Oversized {
            len: len as u64,
            max: MAX_FRAME as u64,
        });
    }
    let mut body = vec![0; len];
    input.read_exact(&mut body)?;
    let mut fields = Fields {
        bytes: &body,
        at: 0,
    };
    let message = fields.message()?;
    if fields.at != body.len() {
        return Err(WireError::Malformed(format!(
            "{} bytes left over after the message",
            body.len() - fields.at
        )));
    }
    Ok(message)
}

/// A body being written.
struct Body(Vec<u8>);

impl Body {
    fn u8(&mut self, value: u8) {
        self.0.push(value);
    }

    fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_be_bytes());
    }

    fn u64(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_be_bytes());
    }

    fn bytes(&mut self, value: &[u8]) {
        // A field over 4 GiB cannot be written; it is far over MAX_FRAME,
        // which `write_message` refuses, so the wrong length never leaves.
        self.u32(value.len() as u32);
        self.0.extend_from_slice(value);
    }

    fn string(&mut self, value: &str) {
        self.bytes(value.as_bytes());
    }

    fn records(&mut self, records: &[Record]) {
        self.u32(records.len() as u32);
        for record in records {
            self.bytes(&record.key);
            self.bytes(&record.value);
        }
    }

    fn conf(&mut self, conf: &TaskConf) {
        self.u32(conf.shuffle);
        self.u32(conf.partitions);
        self.u64(conf.budget);
        self.u32(conf.args.len() as u32);
        for (name, value) in &conf.args {
            self.string(name);
            self.string(value);
        }
        self.records(&conf.side);
    }

    fn message(&mut self, message: &Message) {
        match message {
            Message::Register { addr } => {
                self.u8(1);
                self.string(addr);
            }
            Message::Registered { worker } => {
                self.u8(2);
                self.u32(*worker);
            }
            Message::RunMap(task) => {
                self.u8(3);
                self.conf(&task.conf);
                self.u32(task.map);
                self.string(&task.split.map);
                self.records(&task.split.records);
                match &task.combiner {
                    None => self.u8(0),
                    Some(name) => {
                        self.u8(1);
                        self.string(name);
                    }
                }
            }
            Message::MapDone { sizes } => {
                self.u8(4);
                self.u32(sizes.len() as u32);
                for &size in sizes {
                    self.u64(size);
                }
            }
            Message::RunReduce(task) => {
                self.u8(5);
                self.conf(&task.conf);
                self.u32(task.partition);
                self.string(&task.reduce);
                self.u32(task.blocks.len() as u32);
                for block in &task.blocks {
                    self.u32(block.map);
                    self.string(&block.addr);
                }
                self.u64(task.deadline_ms);
            }
            Message::ReduceDone { records } => {
                self.u8(6);
                self.records(records);
            }
            Message::FetchFailed { map, addr, reason } => {
                self.u8(7);
                self.u32(*map);
                self.string(addr);
                self.string(reason);
            }
            Message::TaskFailed { reason } => {
                self.u8(8);
                self.string(reason);
            }
            Message::Fetch {
                shuffle,
                map,
                partition,
            } => {
                self.u8(9);
                self.u32(*shuffle);
                self.u32(*map);
                self.u32(*partition);
            }
            Message::Block { bytes } => {
                self.u8(10);
                self.bytes(bytes);
            }
            Message::NoBlock { reason } => {
                self.u8(11);
                self.string(reason);
            }
        }
    }
}

/// A body being read, field by field.
struct Fields<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Fields<'_> {
    fn take(&mut self, n: usize, what: &str) -> Result<&[u8], WireError> {
        if self.bytes.len() - self.at < n {
            return Err(WireError::Malformed(format!(
                "{what} runs past the end of the frame"
            )));
        }
        let taken = &self.bytes[self.at..self.at + n];
        self.at += n;
        Ok(taken)
    }

    fn u8(&mut self, what: &str) -> Result<u8, WireError> {
        Ok(self.take(1, what)?[0])
    }

    fn u32(&mut self, what: &str) -> Result<u32, WireError> {
        let bytes = self.take(4, what)?;
        Ok(u32::from_be_bytes(bytes.try_into().expect("four bytes")))
    }

    fn u64(&mut self, what: &str) -> Result<u64, WireError> {
        let bytes = self.take(8, what)?;
        Ok(u64::from_be_bytes(bytes.try_into().expect("eight bytes")))
    }

    fn bytes(&mut self, what: &str) -> Result<Vec<u8>, WireError> {
        let len = self.u32(what)? as usize;
        Ok(self.take(len, what)?.to_vec())
    }

    fn string(&mut self, what: &str) -> Result<String, WireError> {
        String::from_utf8(self.bytes(what)?)
            .map_err(|_| WireError::Malformed(format!("{what} is not UTF-8")))
    }

    /// A count of items, each at least `least` bytes long. The count is
    /// checked against the bytes that are left before anything is
    /// allocated for it.
    fn count(&mut self, least: usize, what: &str) -> Result<usize, WireError> {
        let count = self.u32(what)? as usize;
        if count.saturating_mul(least) > self.bytes.len() - self.at {
            return Err(WireError::Malformed(format!(
                "{what} counts {count} items, more than the frame holds"
            )));
        }
        Ok(count)
    }

    fn records(&mut self, what: &str) -> Result<Vec<Record>, WireError> {
        let count = self.count(8, what)?;
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            let key = self.bytes(what)?;
            let value = self.bytes(what)?;
            records.push(Record { key, value });
        }
        Ok(records)
    }

    fn conf(&mut self) -> Result<TaskConf, WireError> {
        let shuffle = self.u32("the shuffle")?;
        let partitions = self.u32("the partitions")?;
        let budget = self.u64("the budget")?;
        let count = self.count(8, "the args")?;
        let mut args = Vec::with_capacity(count);
        for _ in 0..count {
            args.push((
                self.string("an arg's name")?,
                self.string("an arg's value")?,
            ));
        }
        let side = self.records("the side")?;
        Ok(TaskConf {
            shuffle,
            partitions,
            budget,
            args,
            side,
        })
    }

    fn message(&mut self) -> Result<Message, WireError> {
        let message = match self.u8("the tag")? {
            1 => Message::Register {
                addr: self.string("the address")?,
            },
            2 => Message::Registered {
                worker: self.u32("the worker")?,
            },
            3 => {
                let conf = self.conf()?;
                let map = self.u32("the map task")?;
                let name = self.string("the map function")?;
                let records = self.records("the split")?;
                let combiner = match self.u8("the combiner")? {
                    0 => None,
                    1 => Some(self.string("the combiner")?),
                    other => {
                        return Err(WireError::Malformed(format!("an option byte of {other}")));
                    }
                };
                Message::RunMap(MapTask {
                    conf,
                    map,
                    split: Split { map: name, records },
                    combiner,
                })
            }
            4 => {
                let count = self.count(8, "the sizes")?;
                let mut sizes = Vec::with_capacity(count);
                for _ in 0..count {
                    sizes.push(self.u64("a size")?);
                }
                Message::MapDone { sizes }
            }
            5 => {
                let conf = self.conf()?;
                let partition = self.u32("the partition")?;
                let reduce = self.string("the reduce function")?;
                let count = self.count(8, "the blocks")?;
                let mut blocks = Vec::with_capacity(count);
                for _ in 0..count {
                    blocks.push(BlockLocation {
                        map: self.u32("a block's map task")?,
                        addr: self.string("a block's address")?,
                    });
                }
                let deadline_ms = self.u64("the deadline")?;
                Message::RunReduce(ReduceTask {
                    conf,
                    partition,
                    reduce,
                    blocks,
                    deadline_ms,
                })
            }
            6 => Message::ReduceDone {
                records: self.records("the records")?,
            },
            7 => Message::FetchFailed {
                map: self.u32("the map task")?,
                addr: self.string("the address")?,
                reason: self.string("the reason")?,
            },
            8 => Message::TaskFailed {
                reason: self.string("the reason")?,
            },
            9 => Message::Fetch {
                shuffle: self.u32("the shuffle")?,
                map: self.u32("the map task")?,
                partition: self.u32("the partition")?,
            },
            10 => Message::Block {
                bytes: self.bytes("the block")?,
            },
            11 => Message::NoBlock {
                reason: self.string("the reason")?,
            },
            tag => {
                return Err(WireError::Malformed(format!(
                    "no message has the tag {tag}"
                )));
            }
        };
        Ok(message)
    }
}
