//! Milestone 6: tumbling windows in event time, with a watermark.
//!
//! The standing question of the course: how many check-ins did each
//! station have in every five minutes? A record's key is the station,
//! its timestamp is the moment the gate saw the card, its **event
//! time**, and it may reach the log minutes late (the lesson *Event
//! time, processing time and watermarks*). [`Windows`] counts the
//! records of each key in **tumbling windows** of `size_ms`: the window
//! of a time `t` is `[start, start + size_ms)`, where `start` is `t`
//! rounded down to a multiple of `size_ms` (towards minus infinity for a
//! time before 1970).
//!
//! # The watermark
//!
//! Each partition has a watermark of its own: the largest event time
//! read from it so far, less the **allowance** `allowance_ms`. The
//! watermark of the whole is the **minimum** over the partitions, as an
//! operator with several inputs takes in Flink, and there is none until
//! every partition has given a record: a partition that has said nothing
//! holds everything back.
//!
//! # A record, step by step
//!
//! 1. If there is a watermark and the record's window ends at or before
//!    it, the window has closed: the record is **late**. It is counted
//!    in [`Windows::late`] and dropped, and changes nothing else.
//! 2. Otherwise it adds 1 to the count of its window and its key. A
//!    record with no key counts under the empty key.
//! 3. Its partition's largest event time takes its timestamp, if that is
//!    larger, and the watermark is worked out again.
//! 4. Every window that now ends at or before the watermark **closes**:
//!    its count is emitted as a [`WindowResult`] and its state is freed.
//!    The results come in ascending order of the window's start and then
//!    of the key, byte by byte.
//!
//! So a record behind the watermark is still counted while its window is
//! open (the lesson *Windows, late data and state*): what drops a record
//! is a closed window, not lateness alone.

use std::collections::BTreeMap;

use crate::error::Error;
use crate::group::Group;
use crate::record::Record;
use crate::topic::Topic;

/// The count of one key in one window, emitted when the window closes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WindowResult {
    pub start: i64,
    pub end: i64,
    pub key: Vec<u8>,
    pub count: u64,
}

/// The window `(start, end)` of the time `t` in windows of `size_ms`.
pub fn window_of(t: i64, size_ms: i64) -> (i64, i64) {
    todo!()
}

/// The state of a windowed count: the open windows' counts, each
/// partition's largest event time, and the late records.
#[derive(Clone, Debug)]
pub struct Windows {
    // Yours to choose: the size, the allowance, the largest event time of
    // each partition, the counts of the open windows, and the late
    // records.
}

impl Windows {
    /// No state yet, for windows of `size_ms` (at least 1), an allowance
    /// of `allowance_ms` (at least 0), and input from `partitions`.
    pub fn new(size_ms: i64, allowance_ms: i64, partitions: &[u32]) -> Windows {
        todo!()
    }

    /// Takes one record of `partition`, as this module's documentation
    /// says, and answers the windows it closed. Panics for a partition
    /// that is not one of [`Windows::new`]'s.
    pub fn process(&mut self, partition: u32, record: &Record) -> Vec<WindowResult> {
        todo!()
    }

    /// The watermark, once every partition has given a record.
    pub fn watermark(&self) -> Option<i64> {
        todo!()
    }

    /// The records dropped because their window had closed.
    pub fn late(&self) -> u64 {
        todo!()
    }

    /// The counts held: one entry for each key in each open window. This
    /// is the state a real engine keeps in its state store.
    pub fn open_windows(&self) -> usize {
        todo!()
    }

    /// Milestone 7: the whole state as bytes, in a layout of your own,
    /// for a checkpoint.
    pub fn to_bytes(&self) -> Vec<u8> {
        todo!()
    }

    /// Milestone 7: the state [`Windows::to_bytes`] wrote. The windows it
    /// gives behave exactly as the ones that wrote it.
    ///
    /// # Errors
    ///
    /// [`Error::BadCheckpoint`] when the bytes are not such a state.
    pub fn from_bytes(bytes: &[u8]) -> Result<Windows, Error> {
        todo!()
    }
}

/// One round of a windowed count over a group member: polls `member`
/// for up to `max_records` records of each of its partitions, gives each
/// message to `windows` in the order the poll answered them, and then,
/// if the poll answered any, commits. Answers the windows that closed,
/// in the order they closed.
///
/// This is at least once for the input, and it is not enough for the
/// counts: the commit says the records are done while their counts are
/// only in this process's memory.
///
/// # Errors
///
/// What [`Group::poll`] and [`Group::commit`] answer.
pub fn run_windows(
    group: &mut Group,
    topic: &Topic,
    member: &str,
    generation: u32,
    windows: &mut Windows,
    max_records: usize,
) -> Result<Vec<WindowResult>, Error> {
    todo!()
}
