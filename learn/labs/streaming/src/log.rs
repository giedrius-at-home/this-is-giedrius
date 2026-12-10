//! A log in a directory, kept by Kafka's rules at a small size.
//!
//! - Segments: `<base offset, 20 digits>.log`, each beside its `.index`.
//!   A new segment starts when a record would take the active one past
//!   `segment.bytes` (1 024 unless the log was created with another).
//! - The index is sparse: an entry (4 bytes of offset relative to the
//!   base, 4 bytes of position) is added before a record only when more
//!   than 256 bytes were appended since the last entry, Kafka's
//!   `log.index.interval.bytes` rule, at a sixteenth of its 4 096.
//! - On every open, the active segment is checked record by record; at the
//!   first torn or corrupt record the segment is cut, and its index built
//!   again.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::{Bad, HEAD, Record};

/// More bytes than this since the last index entry earn the next one.
pub const INDEX_INTERVAL: u64 = 256;
/// The segment size of a new log, unless `create` is given another.
pub const SEGMENT_BYTES: u64 = 1024;

pub struct Log {
    dir: PathBuf,
    segment_bytes: u64,
    /// The base offsets of the segments, oldest first.
    pub bases: Vec<u64>,
    active: File,
    index: File,
    size: u64,
    since_entry: u64,
    /// The offset the next append gets.
    pub next: u64,
    /// What recovery did on opening, if anything.
    pub recovered: Option<String>,
}

/// How `find` reached an offset.
pub struct Found {
    pub base: u64,
    /// The index entry the search took: (offset, position).
    pub entry: Option<(u64, u64)>,
    pub entries: usize,
    pub headers: usize,
    /// The record found, the base offset of its segment, and its position
    /// there.
    pub record: Option<(Record, u64, u64)>,
}

pub fn name(base: u64, ext: &str) -> String {
    format!("{base:020}.{ext}")
}

/// Records with their position and length in a segment.
pub type Placed = Vec<(Record, u64, u64)>;

/// The records of a segment file with their positions, up to the first bad
/// one, and what is wrong there.
pub fn scan(bytes: &[u8]) -> (Placed, Option<(u64, Bad)>) {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        match Record::decode(&bytes[pos..]) {
            Ok((record, len)) => {
                out.push((record, pos as u64, len as u64));
                pos += len;
            }
            Err(bad) => return (out, Some((pos as u64, bad))),
        }
    }
    (out, None)
}

/// The index entries Kafka's rule gives these records, and the bytes
/// appended since the last entry.
fn entries(records: &Placed, base: u64) -> (Vec<u8>, u64) {
    let mut index = Vec::new();
    let mut since = 0;
    for (record, pos, len) in records {
        if since > INDEX_INTERVAL {
            index.extend(((record.offset - base) as u32).to_be_bytes());
            index.extend((*pos as u32).to_be_bytes());
            since = 0;
        }
        since += len;
    }
    (index, since)
}

fn append_to(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

impl Log {
    /// Opens the log in `dir`, creating it, with `segment_bytes`, if it is
    /// not there.
    pub fn open(dir: &Path, segment_bytes: Option<u64>) -> io::Result<Log> {
        let config = dir.join("segment.bytes");
        if !config.exists() {
            fs::create_dir_all(dir)?;
            let bytes = segment_bytes.unwrap_or(SEGMENT_BYTES);
            fs::write(&config, format!("{bytes}\n"))?;
        }
        let segment_bytes = fs::read_to_string(&config)?
            .trim()
            .parse()
            .expect("segment.bytes");
        let mut bases: Vec<u64> = fs::read_dir(dir)?
            .filter_map(|e| {
                let name = e.ok()?.file_name().into_string().ok()?;
                name.strip_suffix(".log")?.parse().ok()
            })
            .collect();
        bases.sort_unstable();
        if bases.is_empty() {
            bases.push(0);
        }
        let base = *bases.last().unwrap();
        let path = dir.join(name(base, "log"));
        let bytes = fs::read(&path).unwrap_or_default();
        let (records, bad) = scan(&bytes);
        let mut recovered = None;
        if let Some((pos, bad)) = bad {
            let why = match bad {
                Bad::Torn { need, have } => {
                    format!("is torn: its header asks for {need} bytes and {have} are there")
                }
                Bad::Checksum { stored, computed } => {
                    format!("fails its checksum: stored {stored:08x}, computed {computed:08x}")
                }
            };
            OpenOptions::new().write(true).open(&path)?.set_len(pos)?;
            recovered = Some(format!(
                "recovery: {}: the record at byte {pos} {why}; cut the segment from {} to {pos} bytes",
                name(base, "log"),
                bytes.len()
            ));
        }
        let (index, since_entry) = entries(&records, base);
        fs::write(dir.join(name(base, "index")), index)?;
        let next = records.last().map_or(base, |(r, _, _)| r.offset + 1);
        let size = records.last().map_or(0, |(_, pos, len)| pos + len);
        Ok(Log {
            active: append_to(&path)?,
            index: append_to(&dir.join(name(base, "index")))?,
            dir: dir.to_path_buf(),
            segment_bytes,
            bases,
            size,
            since_entry,
            next,
            recovered,
        })
    }

    /// The first offset the log still holds a segment for.
    pub fn start(&self) -> u64 {
        self.bases[0]
    }

    /// Appends one record and returns its offset. With `torn`, writes only
    /// the first half of its bytes and returns early, as a process killed
    /// in the middle of a write would leave it.
    pub fn append(&mut self, key: &str, value: Option<&str>, torn: bool) -> io::Result<u64> {
        let offset = self.next;
        let record = Record {
            offset,
            key: key.into(),
            value: value.map(Into::into),
        };
        let bytes = record.encode();
        let len = bytes.len() as u64;
        if self.size > 0 && self.size + len > self.segment_bytes {
            self.roll()?;
        }
        if torn {
            self.active.write_all(&bytes[..bytes.len() / 2])?;
            return Ok(offset);
        }
        // The log first, then the index, as Kafka's `LogSegment.append`.
        self.active.write_all(&bytes)?;
        if self.since_entry > INDEX_INTERVAL {
            let mut entry = ((offset - self.base()) as u32).to_be_bytes().to_vec();
            entry.extend((self.size as u32).to_be_bytes());
            self.index.write_all(&entry)?;
            self.since_entry = 0;
        }
        self.since_entry += len;
        self.size += len;
        self.next += 1;
        Ok(offset)
    }

    /// Asks the kernel to put the active segment on the disk.
    pub fn flush(&self) -> io::Result<()> {
        self.active.sync_data()
    }

    fn base(&self) -> u64 {
        *self.bases.last().unwrap()
    }

    fn roll(&mut self) -> io::Result<()> {
        self.bases.push(self.next);
        self.active = append_to(&self.dir.join(name(self.next, "log")))?;
        self.index = append_to(&self.dir.join(name(self.next, "index")))?;
        (self.size, self.since_entry) = (0, 0);
        Ok(())
    }

    fn segment(&self, base: u64) -> Placed {
        scan(&fs::read(self.dir.join(name(base, "log"))).unwrap_or_default()).0
    }

    /// Finds `offset` as a broker does: the segment, the index, the scan.
    /// Records missing from a compacted log are skipped over: the search
    /// stops at the first record at or after `offset`.
    pub fn find(&self, offset: u64) -> io::Result<Found> {
        let at = self.bases.partition_point(|&b| b <= offset) - 1;
        let base = self.bases[at];
        let index = fs::read(self.dir.join(name(base, "index")))?;
        let pairs: Vec<(u64, u64)> = index
            .as_chunks::<8>()
            .0
            .iter()
            .map(|e| {
                let rel = u32::from_be_bytes(e[0..4].try_into().unwrap());
                let pos = u32::from_be_bytes(e[4..8].try_into().unwrap());
                (base + u64::from(rel), u64::from(pos))
            })
            .collect();
        let entry = pairs.iter().rev().find(|(o, _)| *o <= offset).copied();
        let from = entry.map_or(0, |(_, pos)| pos);
        let bytes = fs::read(self.dir.join(name(base, "log")))?;
        let mut found = Found {
            base,
            entry,
            entries: pairs.len(),
            headers: 0,
            record: None,
        };
        let mut pos = from as usize;
        while pos + HEAD <= bytes.len() {
            found.headers += 1;
            let (record, len) = Record::decode(&bytes[pos..]).expect("a checked segment");
            if record.offset >= offset {
                found.record = Some((record, base, pos as u64));
                return Ok(found);
            }
            pos += len;
        }
        // Not in this segment: the first record of a later one.
        for &later in &self.bases[at + 1..] {
            if let Some((record, pos, _)) = self.segment(later).into_iter().next() {
                found.record = Some((record, later, pos));
                return Ok(found);
            }
        }
        Ok(found)
    }

    /// Up to `max` records from `offset` on, across segments.
    pub fn read(&self, offset: u64, max: usize) -> Vec<Record> {
        let mut out = Vec::new();
        let first = self.bases.partition_point(|&b| b <= offset).max(1) - 1;
        for &base in &self.bases[first..] {
            for (record, _, _) in self.segment(base) {
                if record.offset >= offset && out.len() < max {
                    out.push(record);
                }
            }
        }
        out
    }

    /// Deletes the oldest segments until at most `keep` are left; the
    /// active one is never deleted. Returns the base offsets deleted.
    pub fn retain(&mut self, keep: usize) -> io::Result<Vec<u64>> {
        let mut gone = Vec::new();
        while self.bases.len() > keep.max(1) {
            let base = self.bases.remove(0);
            fs::remove_file(self.dir.join(name(base, "log")))?;
            fs::remove_file(self.dir.join(name(base, "index")))?;
            gone.push(base);
        }
        Ok(gone)
    }

    /// One pass of a cleaner: in every segment but the active one, keeps
    /// only the last record of each key among those segments. Tombstones
    /// are kept. Returns (base, records before, records after) per segment.
    pub fn compact(&self) -> io::Result<Vec<(u64, usize, usize)>> {
        let closed = &self.bases[..self.bases.len() - 1];
        let mut last: BTreeMap<String, u64> = BTreeMap::new();
        for &base in closed {
            for (record, _, _) in self.segment(base) {
                last.insert(record.key.clone(), record.offset);
            }
        }
        let mut report = Vec::new();
        for &base in closed {
            let before = self.segment(base);
            let mut kept = Vec::new();
            let mut bytes = Vec::new();
            for (record, _, _) in &before {
                if last[&record.key] == record.offset {
                    let encoded = record.encode();
                    kept.push((record.clone(), bytes.len() as u64, encoded.len() as u64));
                    bytes.extend(encoded);
                }
            }
            // Written aside, then renamed over the old files.
            for (ext, data) in [("log", bytes), ("index", entries(&kept, base).0)] {
                let cleaned = self.dir.join(format!("{}.cleaned", name(base, ext)));
                fs::write(&cleaned, data)?;
                fs::rename(&cleaned, self.dir.join(name(base, ext)))?;
            }
            report.push((base, before.len(), kept.len()));
        }
        Ok(report)
    }
}
