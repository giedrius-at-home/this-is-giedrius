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
    let start = t.div_euclid(size_ms) * size_ms;
    (start, start + size_ms)
}

/// The state of a windowed count: the open windows' counts, each
/// partition's largest event time, and the late records.
#[derive(Clone, Debug)]
pub struct Windows {
    size: i64,
    allowance: i64,
    /// Each partition's largest event time, once it has given a record.
    largest: BTreeMap<u32, Option<i64>>,
    /// The open windows' counts, by the window's start and the key: the
    /// order in which they close and are emitted.
    counts: BTreeMap<(i64, Vec<u8>), u64>,
    late: u64,
}

/// The bytes of a saved state, read from the front.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let Some((head, rest)) = self.bytes.split_first_chunk::<N>() else {
            return Err(Error::BadCheckpoint("the state ends too soon".to_owned()));
        };
        self.bytes = rest;
        Ok(*head)
    }

    fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_be_bytes(self.take()?))
    }

    fn i64(&mut self) -> Result<i64, Error> {
        Ok(i64::from_be_bytes(self.take()?))
    }

    fn u64(&mut self) -> Result<u64, Error> {
        Ok(u64::from_be_bytes(self.take()?))
    }

    fn bytes(&mut self, len: usize) -> Result<Vec<u8>, Error> {
        if self.bytes.len() < len {
            return Err(Error::BadCheckpoint("the state ends too soon".to_owned()));
        }
        let (head, rest) = self.bytes.split_at(len);
        self.bytes = rest;
        Ok(head.to_vec())
    }
}

impl Windows {
    /// No state yet, for windows of `size_ms` (at least 1), an allowance
    /// of `allowance_ms` (at least 0), and input from `partitions`.
    pub fn new(size_ms: i64, allowance_ms: i64, partitions: &[u32]) -> Windows {
        Windows {
            size: size_ms,
            allowance: allowance_ms,
            largest: partitions.iter().map(|&p| (p, None)).collect(),
            counts: BTreeMap::new(),
            late: 0,
        }
    }

    /// Takes one record of `partition`, as this module's documentation
    /// says, and answers the windows it closed. Panics for a partition
    /// that is not one of [`Windows::new`]'s.
    pub fn process(&mut self, partition: u32, record: &Record) -> Vec<WindowResult> {
        assert!(
            self.largest.contains_key(&partition),
            "partition {partition} is not one of these windows' inputs"
        );
        let (start, end) = window_of(record.timestamp, self.size);
        if self.watermark().is_some_and(|watermark| end <= watermark) {
            self.late += 1;
            return Vec::new();
        }
        let key = record.key.clone().unwrap_or_default();
        *self.counts.entry((start, key)).or_insert(0) += 1;
        let largest = self.largest.get_mut(&partition).expect("checked above");
        *largest = (*largest).max(Some(record.timestamp));
        let Some(watermark) = self.watermark() else {
            return Vec::new();
        };
        // The windows that end at or before the watermark are those that
        // start at or before it less a window.
        let open = self.counts.split_off(&(
            watermark.saturating_sub(self.size).saturating_add(1),
            Vec::new(),
        ));
        let closed = std::mem::replace(&mut self.counts, open);
        closed
            .into_iter()
            .map(|((start, key), count)| WindowResult {
                start,
                end: start + self.size,
                key,
                count,
            })
            .collect()
    }

    /// The watermark, once every partition has given a record.
    pub fn watermark(&self) -> Option<i64> {
        self.largest
            .values()
            .map(|largest| largest.map(|t| t.saturating_sub(self.allowance)))
            .collect::<Option<Vec<i64>>>()?
            .into_iter()
            .min()
    }

    /// The records dropped because their window had closed.
    pub fn late(&self) -> u64 {
        self.late
    }

    /// The counts held: one entry for each key in each open window. This
    /// is the state a real engine keeps in its state store.
    pub fn open_windows(&self) -> usize {
        self.counts.len()
    }

    /// Milestone 7: the whole state as bytes, in a layout of your own,
    /// for a checkpoint.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(self.size.to_be_bytes());
        out.extend(self.allowance.to_be_bytes());
        out.extend(self.late.to_be_bytes());
        out.extend((self.largest.len() as u32).to_be_bytes());
        for (partition, largest) in &self.largest {
            out.extend(partition.to_be_bytes());
            match largest {
                None => out.push(0),
                Some(t) => {
                    out.push(1);
                    out.extend(t.to_be_bytes());
                }
            }
        }
        out.extend((self.counts.len() as u32).to_be_bytes());
        for ((start, key), count) in &self.counts {
            out.extend(start.to_be_bytes());
            out.extend((key.len() as u32).to_be_bytes());
            out.extend(key);
            out.extend(count.to_be_bytes());
        }
        out
    }

    /// Milestone 7: the state [`Windows::to_bytes`] wrote. The windows it
    /// gives behave exactly as the ones that wrote it.
    ///
    /// # Errors
    ///
    /// [`Error::BadCheckpoint`] when the bytes are not such a state.
    pub fn from_bytes(bytes: &[u8]) -> Result<Windows, Error> {
        let mut reader = Reader { bytes };
        let size = reader.i64()?;
        let allowance = reader.i64()?;
        let late = reader.u64()?;
        if size < 1 || allowance < 0 {
            return Err(Error::BadCheckpoint(format!(
                "windows of {size} ms with an allowance of {allowance} ms"
            )));
        }
        let mut largest = BTreeMap::new();
        for _ in 0..reader.u32()? {
            let partition = reader.u32()?;
            let t = match reader.take::<1>()?[0] {
                0 => None,
                1 => Some(reader.i64()?),
                flag => return Err(Error::BadCheckpoint(format!("a flag of {flag}"))),
            };
            largest.insert(partition, t);
        }
        let mut counts = BTreeMap::new();
        for _ in 0..reader.u32()? {
            let start = reader.i64()?;
            let len = reader.u32()? as usize;
            let key = reader.bytes(len)?;
            counts.insert((start, key), reader.u64()?);
        }
        if !reader.bytes.is_empty() {
            return Err(Error::BadCheckpoint("bytes after the state".to_owned()));
        }
        Ok(Windows {
            size,
            allowance,
            largest,
            counts,
            late,
        })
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
    let messages = group.poll(topic, member, generation, max_records)?;
    let mut results = Vec::new();
    for message in &messages {
        results.extend(windows.process(message.partition, &message.record));
    }
    if !messages.is_empty() {
        group.commit(member, generation)?;
    }
    Ok(results)
}
