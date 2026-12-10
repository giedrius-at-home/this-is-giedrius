//! Milestones 2 and 3: a segmented log with a sparse index, and its
//! recovery.
//!
//! A log is a folder of **segments**, as a Kafka partition is (the
//! lesson *The log: append-only, ordered, replayable*). A segment is two
//! files named after the offset of its first record, its **base offset**,
//! in 20 digits:
//!
//! ```text
//! checkins-0/00000000000000000000.log      batches, one after the other
//! checkins-0/00000000000000000000.index    the sparse index of that file
//! checkins-0/00000000000000001637.log
//! checkins-0/00000000000000001637.index
//! ```
//!
//! Only the last segment, the **active** one, is written to.
//!
//! # Appending
//!
//! An append writes one batch ([`crate::record`]) of the records it is
//! given, at the next offsets. Before it writes, it **rolls** when the
//! active segment is not empty and the batch would take it over
//! [`LogConfig::segment_bytes`]: a new segment starts whose base offset
//! is the log's next offset. A batch larger than `segment_bytes` alone
//! in its segment is allowed.
//!
//! # The index
//!
//! The `.index` file is a run of 8-byte entries, each two big-endian
//! `u32`: a batch's base offset less the segment's base offset, and the
//! position in the `.log` file where the batch starts. It is **sparse**,
//! by Kafka's rule: the segment counts the bytes appended to it since its
//! last entry, starting at 0 when it is made. When a batch is appended
//! and that count is over [`LogConfig::index_interval_bytes`], the batch
//! gets an entry and the count goes back to 0; then the batch's bytes
//! are added to the count. So the first batch of a segment never has an
//! entry (its position is 0 anyway), and no more than
//! `index_interval_bytes` of log ever lie between a batch and the entry
//! before it. A segment's index is a function of its `.log` alone, and
//! the tests compare it byte for byte.
//!
//! # Reading
//!
//! [`Log::read`] finds the segment of the offset (the last whose base
//! offset is at or below it), searches the index for the last entry at
//! or below the offset, and from that position steps through the
//! batches, reading only their headers, to the first batch whose last
//! offset is at or past the offset. It reads at most
//! `index_interval_bytes` of the `.log` before that batch, plus one
//! header ([`crate::HEADER_LEN`] bytes) for each batch it returns and
//! one more: the test counts the bytes read from `.log` files (the
//! index may be read from memory or from its file, as you like).
//!
//! # Flushing
//!
//! A write goes to the page cache; a **flush** syncs the active
//! segment's `.log` and then its `.index` ([`crate::Storage::sync`]), so
//! that what was appended survives a power failure. [`Flush`] says when
//! appends flush. A roll flushes the segment it closes, whatever the
//! policy; [`Log::flush`] flushes when it is called. Every flush starts
//! the count of [`Flush::Every`] again, and the append that rolled is
//! the first one counted after the roll's flush.
//!
//! # Recovery
//!
//! A process can stop in the middle of an append, and the disk can hold
//! damage. So [`Log::open`] checks the active segment batch by batch from
//! its start: a batch is good when it decodes whole (checksum and all,
//! [`crate::Batch::decode`]) and its base offset is the one that should
//! come next (the segment's base offset for the first, the last batch's
//! last offset + 1 after that). At the first batch that is not good, the
//! `.log` is cut there, and everything after it is gone. Then the active
//! segment's index is written again from what is left, if it differs
//! from what the file holds.
//!
//! The other segments are trusted, as Kafka trusts the segments a clean
//! shutdown flushed; only their indexes are checked. An index is
//! **stale**, and is written again from its `.log`, when the file is
//! missing, when its length is not a multiple of 8, when its offsets or
//! its positions do not strictly increase, or when a position is at or
//! past the end of the `.log`. An index that is none of these is used as
//! it is, even if it has fewer entries than the rule would give. A
//! damaged batch in an older segment is found when a read reaches it, as
//! [`Error::Corrupt`].

use std::sync::Arc;

use crate::error::Error;
use crate::record::{Batch, DecodeError, HEADER_LEN, Header, MAX_BATCH_BYTES, Record};
use crate::storage::Storage;

/// When appends flush.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flush {
    /// After every append: nothing acknowledged is lost to a power
    /// failure, at the price of a sync each time.
    EveryAppend,
    /// After every n-th append since the last flush (n ≥ 1). Kafka's
    /// `log.flush.interval.messages` is this rule counted in records.
    Every(u64),
    /// Appends never flush; rolls and [`Log::flush`] still do. Kafka's
    /// default: it leaves durability to replication and the page cache.
    Never,
}

/// How a log cuts and indexes its segments, and when it flushes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogConfig {
    /// The largest a segment grows before the next batch starts a new
    /// one. Kafka's `log.segment.bytes` is 1 GiB.
    pub segment_bytes: u64,
    /// The bytes of log between two index entries, at most. Kafka's
    /// `log.index.interval.bytes` is 4096.
    pub index_interval_bytes: u64,
    pub flush: Flush,
}

impl Default for LogConfig {
    /// Segments of 1 MiB, an entry every 4096 bytes, and [`Flush::Never`].
    fn default() -> LogConfig {
        LogConfig {
            segment_bytes: 1 << 20,
            index_interval_bytes: 4096,
            flush: Flush::Never,
        }
    }
}

/// What [`Log::open`] repaired.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recovery {
    /// The bytes cut from the end of the active segment's `.log`.
    pub truncated_bytes: u64,
    /// The base offsets of the segments whose index was written again,
    /// in ascending order.
    pub rebuilt_indexes: Vec<u64>,
}

/// The path of a segment's `.log` in the log's folder `dir`:
/// `log_path("checkins-0", 1637)` is
/// `checkins-0/00000000000000001637.log`.
pub fn log_path(dir: &str, base: u64) -> String {
    todo!()
}

/// The path of a segment's `.index`, beside its `.log`.
pub fn index_path(dir: &str, base: u64) -> String {
    todo!()
}

/// An append-only log of batches in one folder of a storage.
pub struct Log {
    // Yours to choose: the storage, the folder, the configuration, each
    // segment (its base offset, its size, its index entries, the count
    // since its last entry), the next offset, the appends since the last
    // flush, and what open repaired.
}

impl Log {
    /// Opens the log in the folder `dir` of `storage`, recovering it as
    /// this module's documentation says. A folder with no `.log` file is
    /// a new log: its first segment, of base offset 0, is made at once,
    /// as two empty files.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the storage fails.
    pub fn open(storage: Arc<dyn Storage>, dir: &str, config: LogConfig) -> Result<Log, Error> {
        todo!()
    }

    /// Appends `records` as one batch at the next offsets, and answers
    /// the offset of the first. The records are written as they are,
    /// timestamps included.
    ///
    /// # Errors
    ///
    /// [`Error::EmptyBatch`] for no records and [`Error::TooLarge`] for a
    /// batch over [`MAX_BATCH_BYTES`], both before anything is written;
    /// [`Error::Io`] when the storage fails.
    pub fn append(&mut self, records: &[Record]) -> Result<u64, Error> {
        todo!()
    }

    /// Reads from offset `from`: the first batch that holds a record at
    /// or after it, and the batches after it in the same segment while
    /// all of them, the first included, are at most `max_bytes` encoded.
    /// The first
    /// batch is returned whatever its size, so a read always makes
    /// progress. A batch is returned whole, so it may start before
    /// `from`: skipping those records is the reader's work, as it is a
    /// Kafka consumer's. If a segment holds no record at or after `from`
    /// (compaction can empty a segment's end, or all of it), the read
    /// goes on in the next segment.
    ///
    /// Reading at [`Log::next_offset`] answers no batches.
    ///
    /// # Errors
    ///
    /// [`Error::OffsetOutOfRange`] when `from` is below
    /// [`Log::start_offset`] or above [`Log::next_offset`];
    /// [`Error::Corrupt`] when a batch it reads does not decode;
    /// [`Error::Io`] when the storage fails.
    pub fn read(&self, from: u64, max_bytes: u64) -> Result<Vec<Batch>, Error> {
        todo!()
    }

    /// The offset of the first record the log may still hold: the base
    /// offset of its first segment.
    pub fn start_offset(&self) -> u64 {
        todo!()
    }

    /// The offset the next record appended will get.
    pub fn next_offset(&self) -> u64 {
        todo!()
    }

    /// The base offsets of the segments, in ascending order.
    pub fn segments(&self) -> Vec<u64> {
        todo!()
    }

    /// The bytes of the log: the sum of its `.log` files' lengths.
    pub fn size_bytes(&self) -> u64 {
        todo!()
    }

    /// Flushes the active segment now.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the storage fails.
    pub fn flush(&mut self) -> Result<(), Error> {
        todo!()
    }

    /// What [`Log::open`] repaired.
    pub fn recovery(&self) -> &Recovery {
        todo!()
    }

    /// Milestone 4: deletes whole segments by retention, oldest first,
    /// never the active one, and answers their base offsets.
    ///
    /// By age: a segment is past retention when `now_ms` less the largest
    /// timestamp of its records is over `retention_ms` (an empty segment
    /// always is). By size: while the log's bytes without its oldest
    /// segment are still at least `retention_bytes`, the oldest segment
    /// goes, as Kafka's `log.retention.bytes` works. Deleting stops at
    /// the first segment that neither rule removes. `None` switches a
    /// rule off. The start offset becomes the base offset of the first
    /// segment left.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the storage fails, and [`Error::Corrupt`] when
    /// a batch read for its timestamp does not decode.
    pub fn delete_old(
        &mut self,
        now_ms: i64,
        retention_ms: Option<i64>,
        retention_bytes: Option<u64>,
    ) -> Result<Vec<u64>, Error> {
        todo!()
    }

    /// Milestone 4: compacts every segment but the active one.
    ///
    /// Of the records in those segments, a record with a key is kept only
    /// when it is the last record of its key among them; a record with
    /// no key is always kept. A kept tombstone goes too once `now_ms`
    /// less its timestamp is over `delete_retention_ms`, after readers
    /// have had that long to see the deletion.
    ///
    /// No record's offset changes: what is left keeps its offsets, with
    /// gaps where records went. A batch keeps the records it has left
    /// (its base offset becomes its first one's) and disappears if it has
    /// none; a segment keeps its name, and stays, empty, if it has no
    /// batch left. Each segment's `.log` and `.index` are replaced by
    /// writing new files and renaming them over the old ones, so a reader
    /// sees the segment before or after, never half of it. The active
    /// segment is not looked at, so a key whose newest record is there
    /// keeps its last record in the older segments too, as in Kafka.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the storage fails, and [`Error::Corrupt`] when
    /// a batch does not decode.
    pub fn compact(&mut self, now_ms: i64, delete_retention_ms: i64) -> Result<(), Error> {
        todo!()
    }
}
