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

use std::collections::HashMap;
use std::io;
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
    format!("{dir}/{base:020}.log")
}

/// The path of a segment's `.index`, beside its `.log`.
pub fn index_path(dir: &str, base: u64) -> String {
    format!("{dir}/{base:020}.index")
}

/// An append-only log of batches in one folder of a storage.
pub struct Log {
    storage: Arc<dyn Storage>,
    dir: String,
    config: LogConfig,
    /// At least one; the last is the active segment.
    segments: Vec<Segment>,
    next: u64,
    /// Appends since the last flush.
    unflushed: u64,
    recovery: Recovery,
}

/// One segment, as the log keeps it in memory.
struct Segment {
    base: u64,
    /// The bytes of its `.log`.
    size: u64,
    /// Its index: offsets relative to `base`, and positions.
    index: Vec<(u32, u32)>,
    /// The bytes appended since its last index entry.
    since_entry: u64,
}

/// What a scan of a segment's `.log` from its start found.
struct Scan {
    /// The bytes of the good batches.
    good_len: u64,
    /// The offset after the last good batch's last record.
    next: u64,
    index: Vec<(u32, u32)>,
    since_entry: u64,
}

/// The index entries of a file's bytes, or `None` when the length is
/// not a multiple of 8.
fn parse_index(bytes: &[u8]) -> Option<Vec<(u32, u32)>> {
    if !bytes.len().is_multiple_of(8) {
        return None;
    }
    let (entries, _) = bytes.as_chunks::<8>();
    Some(
        entries
            .iter()
            .map(|entry| {
                let (offset, position) = entry.split_at(4);
                (
                    u32::from_be_bytes(offset.try_into().expect("four bytes")),
                    u32::from_be_bytes(position.try_into().expect("four bytes")),
                )
            })
            .collect(),
    )
}

fn index_bytes(index: &[(u32, u32)]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(index.len() * 8);
    for (offset, position) in index {
        bytes.extend(offset.to_be_bytes());
        bytes.extend(position.to_be_bytes());
    }
    bytes
}

/// Whether an index can be trusted for a `.log` of `size` bytes.
fn index_is_sound(index: &[(u32, u32)], size: u64) -> bool {
    index.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1)
        && index
            .iter()
            .all(|&(_, position)| u64::from(position) < size)
}

/// Kafka's rule for a sparse index, applied as batches are written one
/// after the other: answers whether the batch about to be written at
/// `position` gets an entry, and counts its `len` bytes.
fn index_rule(since_entry: &mut u64, interval: u64, len: u64) -> bool {
    let entry = *since_entry > interval;
    if entry {
        *since_entry = 0;
    }
    *since_entry += len;
    entry
}

impl Log {
    fn corrupt(&self, base: u64, position: u64, error: DecodeError) -> Error {
        Error::Corrupt {
            path: log_path(&self.dir, base),
            position,
            error,
        }
    }

    /// Reads exactly `len` bytes at `position` of segment `base`, or says
    /// the segment ends in the middle of a batch.
    fn read_exact(&self, base: u64, position: u64, len: u64) -> Result<Vec<u8>, Error> {
        let mut buf = vec![0; len as usize];
        let read = self
            .storage
            .read_at(&log_path(&self.dir, base), position, &mut buf)?;
        if read < buf.len() {
            return Err(self.corrupt(base, position, DecodeError::Truncated));
        }
        Ok(buf)
    }

    fn header_at(&self, base: u64, position: u64) -> Result<Header, Error> {
        let bytes = self.read_exact(base, position, HEADER_LEN as u64)?;
        Header::parse(&bytes).map_err(|error| self.corrupt(base, position, error))
    }

    fn batch_at(&self, base: u64, position: u64, len: u64) -> Result<Batch, Error> {
        let bytes = self.read_exact(base, position, len)?;
        Batch::decode(&bytes)
            .map(|(batch, _)| batch)
            .map_err(|error| self.corrupt(base, position, error))
    }

    /// Every batch of a segment, read whole.
    fn batches_in(&self, segment: &Segment) -> Result<Vec<Batch>, Error> {
        let bytes = self.storage.read_all(&log_path(&self.dir, segment.base))?;
        let mut batches = Vec::new();
        let mut position = 0;
        while position < bytes.len() {
            let (batch, len) = Batch::decode(&bytes[position..])
                .map_err(|error| self.corrupt(segment.base, position as u64, error))?;
            batches.push(batch);
            position += len;
        }
        Ok(batches)
    }

    /// Scans the `.log` of segment `base`, `size` bytes, from its start.
    /// With `check`, a batch must decode whole and start at the offset
    /// that comes next, and the scan stops at the first that does not;
    /// without, the segment is trusted and only the headers are read.
    fn scan(&self, base: u64, size: u64, check: bool) -> Result<Scan, Error> {
        let path = log_path(&self.dir, base);
        let mut scan = Scan {
            good_len: 0,
            next: base,
            index: Vec::new(),
            since_entry: 0,
        };
        let mut header = [0; HEADER_LEN];
        while scan.good_len < size {
            let position = scan.good_len;
            let read = self.storage.read_at(&path, position, &mut header)?;
            let Ok(head) = Header::parse(&header[..read]) else {
                break;
            };
            if check {
                if head.base_offset != scan.next || position + head.total_len() > size {
                    break;
                }
                let mut whole = vec![0; head.total_len() as usize];
                if self.storage.read_at(&path, position, &mut whole)? < whole.len()
                    || Batch::decode(&whole).is_err()
                {
                    break;
                }
            }
            if index_rule(
                &mut scan.since_entry,
                self.config.index_interval_bytes,
                head.total_len(),
            ) {
                scan.index
                    .push(((head.base_offset - base) as u32, position as u32));
            }
            scan.good_len += head.total_len();
            scan.next = head.last_offset() + 1;
        }
        Ok(scan)
    }

    /// The largest timestamp in a segment, from its batches' headers.
    fn newest(&self, segment: &Segment) -> Result<Option<i64>, Error> {
        let mut newest = None;
        let mut position = 0;
        while position < segment.size {
            let header = self.header_at(segment.base, position)?;
            newest = newest.max(Some(header.max_timestamp));
            position += header.total_len();
        }
        Ok(newest)
    }

    /// Writes a file under a temporary name and renames it into place.
    fn replace(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let temporary = format!("{path}.cleaned");
        self.storage.write(&temporary, bytes)?;
        self.storage.rename(&temporary, path)
    }

    fn active(&mut self) -> &mut Segment {
        self.segments.last_mut().expect("a log has a segment")
    }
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
        let mut bases: Vec<u64> = storage
            .list(dir)?
            .iter()
            .filter_map(|name| name.strip_suffix(".log"))
            .filter(|stem| stem.len() == 20)
            .filter_map(|stem| stem.parse().ok())
            .collect();
        bases.sort_unstable();
        let mut log = Log {
            storage,
            dir: dir.to_owned(),
            config,
            segments: Vec::new(),
            next: 0,
            unflushed: 0,
            recovery: Recovery::default(),
        };
        if bases.is_empty() {
            log.storage.write(&log_path(dir, 0), &[])?;
            log.storage.write(&index_path(dir, 0), &[])?;
            log.segments.push(Segment {
                base: 0,
                size: 0,
                index: Vec::new(),
                since_entry: 0,
            });
            return Ok(log);
        }
        let last = bases.len() - 1;
        for (at, &base) in bases.iter().enumerate() {
            let size = log.storage.len(&log_path(dir, base))?;
            let on_disk = match log.storage.read_all(&index_path(dir, base)) {
                Ok(bytes) => Some(bytes),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.into()),
            };
            let segment = if at < last {
                // A segment that is no longer written to: trusted, its index
                // checked.
                match on_disk.as_deref().and_then(parse_index) {
                    Some(index) if index_is_sound(&index, size) => Segment {
                        base,
                        size,
                        index,
                        since_entry: 0,
                    },
                    _ => {
                        let scan = log.scan(base, size, false)?;
                        log.storage
                            .write(&index_path(dir, base), &index_bytes(&scan.index))?;
                        log.recovery.rebuilt_indexes.push(base);
                        Segment {
                            base,
                            size,
                            index: scan.index,
                            since_entry: 0,
                        }
                    }
                }
            } else {
                // The active segment: checked batch by batch, cut after the last
                // good one, and its index made to match.
                let scan = log.scan(base, size, true)?;
                if scan.good_len < size {
                    log.storage.truncate(&log_path(dir, base), scan.good_len)?;
                    log.recovery.truncated_bytes = size - scan.good_len;
                }
                let wanted = index_bytes(&scan.index);
                if on_disk.as_deref() != Some(&wanted[..]) {
                    log.storage.write(&index_path(dir, base), &wanted)?;
                    log.recovery.rebuilt_indexes.push(base);
                }
                log.next = scan.next;
                Segment {
                    base,
                    size: scan.good_len,
                    index: scan.index,
                    since_entry: scan.since_entry,
                }
            };
            log.segments.push(segment);
        }
        Ok(log)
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
        if records.is_empty() {
            return Err(Error::EmptyBatch);
        }
        let batch = Batch::new(self.next, records.to_vec());
        let len = batch.encoded_len() as u64;
        if len > MAX_BATCH_BYTES as u64 {
            return Err(Error::TooLarge { bytes: len });
        }
        let bytes = batch.encode();
        let active = self.active();
        if active.size > 0 && active.size + len > self.config.segment_bytes {
            self.flush()?;
            let base = self.next;
            self.storage.write(&log_path(&self.dir, base), &[])?;
            self.storage.write(&index_path(&self.dir, base), &[])?;
            self.segments.push(Segment {
                base,
                size: 0,
                index: Vec::new(),
                since_entry: 0,
            });
        }
        let interval = self.config.index_interval_bytes;
        let (base, position) = {
            let active = self.active();
            (active.base, active.size)
        };
        self.storage.append(&log_path(&self.dir, base), &bytes)?;
        let item = ((self.next - base) as u32, position as u32);
        let active = self.active();
        let entry = index_rule(&mut active.since_entry, interval, len);
        active.size += len;
        if entry {
            active.index.push(item);
            self.storage
                .append(&index_path(&self.dir, base), &index_bytes(&[item]))?;
        }
        let first = self.next;
        self.next = batch.last_offset() + 1;
        self.unflushed += 1;
        match self.config.flush {
            Flush::EveryAppend => self.flush()?,
            Flush::Every(n) if self.unflushed >= n => self.flush()?,
            _ => {}
        }
        Ok(first)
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
        if from < self.start_offset() || from > self.next {
            return Err(Error::OffsetOutOfRange {
                offset: from,
                start: self.start_offset(),
                end: self.next,
            });
        }
        let first = self.segments.partition_point(|s| s.base <= from) - 1;
        for segment in &self.segments[first..] {
            // Where to start the scan: the last index entry at or below `from`,
            // in the segment that holds it; the start of any later segment.
            let mut position = 0;
            if segment.base <= from {
                let entries = segment
                    .index
                    .partition_point(|&(offset, _)| segment.base + u64::from(offset) <= from);
                if entries > 0 {
                    position = u64::from(segment.index[entries - 1].1);
                }
            }
            while position < segment.size {
                let header = self.header_at(segment.base, position)?;
                if header.last_offset() < from {
                    position += header.total_len();
                    continue;
                }
                // The first batch that holds `from` or a record after it.
                let mut batches =
                    vec![self.batch_at(segment.base, position, header.total_len())?];
                let mut used = header.total_len();
                position += header.total_len();
                while position < segment.size {
                    let header = self.header_at(segment.base, position)?;
                    if used + header.total_len() > max_bytes {
                        break;
                    }
                    batches.push(self.batch_at(segment.base, position, header.total_len())?);
                    used += header.total_len();
                    position += header.total_len();
                }
                return Ok(batches);
            }
        }
        Ok(Vec::new())
    }

    /// The offset of the first record the log may still hold: the base
    /// offset of its first segment.
    pub fn start_offset(&self) -> u64 {
        self.segments[0].base
    }

    /// The offset the next record appended will get.
    pub fn next_offset(&self) -> u64 {
        self.next
    }

    /// The base offsets of the segments, in ascending order.
    pub fn segments(&self) -> Vec<u64> {
        self.segments.iter().map(|s| s.base).collect()
    }

    /// The bytes of the log: the sum of its `.log` files' lengths.
    pub fn size_bytes(&self) -> u64 {
        self.segments.iter().map(|s| s.size).sum()
    }

    /// Flushes the active segment now.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the storage fails.
    pub fn flush(&mut self) -> Result<(), Error> {
        let base = self.active().base;
        self.storage.sync(&log_path(&self.dir, base))?;
        self.storage.sync(&index_path(&self.dir, base))?;
        self.unflushed = 0;
        Ok(())
    }

    /// What [`Log::open`] repaired.
    pub fn recovery(&self) -> &Recovery {
        &self.recovery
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
        let mut deleted = Vec::new();
        while self.segments.len() > 1 {
            let oldest = &self.segments[0];
            let by_age = match retention_ms {
                None => false,
                Some(retention) => match self.newest(oldest)? {
                    None => true,
                    Some(newest) => now_ms.saturating_sub(newest) > retention,
                },
            };
            let by_size =
                retention_bytes.is_some_and(|limit| self.size_bytes() - oldest.size >= limit);
            if !by_age && !by_size {
                break;
            }
            let base = oldest.base;
            self.storage.remove(&log_path(&self.dir, base))?;
            self.storage.remove(&index_path(&self.dir, base))?;
            self.segments.remove(0);
            deleted.push(base);
        }
        Ok(deleted)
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
        let sealed = self.segments.len() - 1;
        // The offset of each key's last record among the sealed segments.
        let mut last: HashMap<Vec<u8>, u64> = HashMap::new();
        for segment in &self.segments[..sealed] {
            for batch in self.batches_in(segment)? {
                for (offset, record) in batch.records {
                    if let Some(key) = record.key {
                        last.insert(key, offset);
                    }
                }
            }
        }
        let keep = |offset: u64, record: &Record| match &record.key {
            None => true,
            Some(key) => {
                last[key] == offset
                    && !(record.value.is_none()
                        && now_ms.saturating_sub(record.timestamp) > delete_retention_ms)
            }
        };
        for at in 0..sealed {
            let batches = self.batches_in(&self.segments[at])?;
            let base = self.segments[at].base;
            let mut bytes = Vec::new();
            let mut index = Vec::new();
            let mut since_entry = 0;
            for batch in batches {
                let records: Vec<(u64, Record)> = batch
                    .records
                    .into_iter()
                    .filter(|(offset, record)| keep(*offset, record))
                    .collect();
                if records.is_empty() {
                    continue;
                }
                let kept = Batch { records };
                let encoded = kept.encode();
                if index_rule(
                    &mut since_entry,
                    self.config.index_interval_bytes,
                    encoded.len() as u64,
                ) {
                    index.push(((kept.base_offset() - base) as u32, bytes.len() as u32));
                }
                bytes.extend(encoded);
            }
            self.replace(&log_path(&self.dir, base), &bytes)?;
            self.replace(&index_path(&self.dir, base), &index_bytes(&index))?;
            let segment = &mut self.segments[at];
            segment.size = bytes.len() as u64;
            segment.index = index;
        }
        Ok(())
    }
}
