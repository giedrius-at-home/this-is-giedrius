//! Milestone 3: recovery after a torn or damaged tail, and the flush
//! policy.
//!
//! Run with `cargo test --test m3_recovery`.
//!
//! A process that stops in the middle of an append leaves part of a
//! batch at the end of the active segment; a disk can hand back a byte
//! that is not the one written. The tests do both to the files
//! themselves, at every byte of the last two batches, then open the log
//! and hold it to the rules of `src/log.rs`: everything before the first
//! bad batch is kept, nothing after it, and the index matches what is
//! left. Then they count the syncs each flush policy makes.

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use common::{Counting, TempDir, close, read_all, varied};
use stream_log::{
    Batch, DecodeError, Error, Flush, Log, LogConfig, Record, Recovery, Storage, index_path,
    log_path,
};

fn config(segment_bytes: u64, index_interval_bytes: u64, flush: Flush) -> LogConfig {
    LogConfig {
        segment_bytes,
        index_interval_bytes,
        flush,
    }
}

/// `varied` records in batches of 1 to 4.
fn batches(records: usize, seed: u64) -> Vec<Vec<Record>> {
    let mut all = varied(records, seed);
    let mut out = Vec::new();
    while !all.is_empty() {
        let take = (1 + out.len() % 4).min(all.len());
        out.push(all.drain(..take).collect());
    }
    out
}

fn fill(log: &mut Log, batches: &[Vec<Record>]) -> Vec<(u64, Record)> {
    let mut written = Vec::new();
    for batch in batches {
        let base = log.append(batch).expect("an append");
        for (i, record) in batch.iter().enumerate() {
            written.push((base + i as u64, record.clone()));
        }
    }
    written
}

/// The batches of a `.log` file's bytes, with their positions.
fn decode_all(bytes: &[u8]) -> Vec<(usize, Batch)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let (batch, len) = Batch::decode(&bytes[at..]).expect("a whole batch");
        out.push((at, batch));
        at += len;
    }
    out
}

/// The index Kafka's rule gives batches at these positions.
fn index_of(batches: &[(usize, Batch)], end: usize, base: u64, interval: u64) -> Vec<u8> {
    let mut index = Vec::new();
    let mut since = 0;
    for (i, (position, batch)) in batches.iter().enumerate() {
        if since > interval {
            index.extend(((batch.base_offset() - base) as u32).to_be_bytes());
            index.extend((*position as u32).to_be_bytes());
            since = 0;
        }
        let next = batches.get(i + 1).map_or(end, |(p, _)| *p);
        since += (next - position) as u64;
    }
    index
}

/// A log of a few segments, its records, and the paths of its active
/// segment's files.
struct Damaged {
    dir: TempDir,
    config: LogConfig,
    written: Vec<(u64, Record)>,
    base: u64,
    log_file: PathBuf,
    index_file: PathBuf,
    log_bytes: Vec<u8>,
    index_bytes: Vec<u8>,
}

impl Damaged {
    fn new(seed: u64) -> Damaged {
        let dir = TempDir::new("damage");
        let config = config(3_000, 300, Flush::Never);
        let mut log = Log::open(dir.disk(), "t-0", config).unwrap();
        let mut written = fill(&mut log, &batches(160, seed));
        // Small batches at the end, until the active segment has five.
        loop {
            let base = *log.segments().last().unwrap();
            let bytes = fs::read(dir.path().join(log_path("t-0", base))).unwrap();
            if decode_all(&bytes).len() >= 5 {
                break;
            }
            let tail = vec![Record::new(7, "tail", vec![b't'; 20])];
            written.extend(fill(&mut log, &[tail]));
        }
        let base = *log.segments().last().unwrap();
        assert!(log.segments().len() >= 3, "a log of several segments");
        let log_file = dir.path().join(log_path("t-0", base));
        let index_file = dir.path().join(index_path("t-0", base));
        let log_bytes = fs::read(&log_file).unwrap();
        let index_bytes = fs::read(&index_file).unwrap();
        Damaged {
            dir,
            config,
            written,
            base,
            log_file,
            index_file,
            log_bytes,
            index_bytes,
        }
    }

    /// Puts the active segment back as it was written, then writes
    /// `bytes` as its `.log`.
    fn damage(&self, bytes: &[u8]) {
        // A segment that a check's append rolled to goes.
        for entry in fs::read_dir(self.dir.path().join("t-0")).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name[..20].parse::<u64>().unwrap() > self.base {
                fs::remove_file(path).unwrap();
            }
        }
        fs::write(&self.log_file, bytes).unwrap();
        fs::write(&self.index_file, &self.index_bytes).unwrap();
    }

    /// Opens the log and checks that it holds exactly the batches of the
    /// active segment that start before `good`, a batch boundary.
    fn check(&self, good: usize, what: &str) {
        let before = fs::read(&self.index_file).ok();
        let damaged_len = fs::read(&self.log_file).unwrap().len();
        let mut log = Log::open(self.dir.disk(), "t-0", self.config)
            .unwrap_or_else(|e| panic!("{what}: the log does not open: {e}"));
        let kept: Vec<(usize, Batch)> = decode_all(&self.log_bytes)
            .into_iter()
            .filter(|(p, _)| *p < good)
            .collect();
        let next = kept.last().map_or(self.base, |(_, b)| b.last_offset() + 1);
        assert_eq!(log.next_offset(), next, "{what}: the next offset");
        assert_eq!(
            fs::read(&self.log_file).unwrap(),
            self.log_bytes[..good],
            "{what}: the .log is cut after the last good batch"
        );
        let index = index_of(&kept, good, self.base, self.config.index_interval_bytes);
        assert_eq!(
            fs::read(&self.index_file).unwrap(),
            index,
            "{what}: the index matches what is left"
        );
        let rebuilt = if before.as_ref() == Some(&index) {
            vec![]
        } else {
            vec![self.base]
        };
        assert_eq!(
            log.recovery(),
            &Recovery {
                truncated_bytes: (damaged_len - good) as u64,
                rebuilt_indexes: rebuilt,
            },
            "{what}: what open repaired"
        );
        let want: Vec<(u64, Record)> = self
            .written
            .iter()
            .filter(|(o, _)| *o < next)
            .cloned()
            .collect();
        assert_eq!(read_all(&log, 0, 2_000), want, "{what}: the records kept");
        // The log goes on from there, and opens clean afterwards.
        let more = vec![Record::new(99, "after", "the repair")];
        assert_eq!(log.append(&more).unwrap(), next, "{what}: the next append");
        close(log);
        let log = Log::open(self.dir.disk(), "t-0", self.config).unwrap();
        assert_eq!(log.recovery(), &Recovery::default(), "{what}: opened again");
        assert_eq!(log.next_offset(), next + 1);
    }
}

#[test]
fn a_clean_log_opens_with_nothing_to_repair() {
    let d = Damaged::new(1);
    let log = Log::open(d.dir.disk(), "t-0", d.config).unwrap();
    assert_eq!(log.recovery(), &Recovery::default());
    assert_eq!(log.next_offset(), d.written.len() as u64);
    assert_eq!(read_all(&log, 0, 2_000), d.written);
}

#[test]
fn a_tail_cut_at_any_byte_of_the_last_two_batches_is_cut_back_to_a_whole_batch() {
    let d = Damaged::new(2);
    let batches = decode_all(&d.log_bytes);
    let starts: Vec<usize> = batches.iter().map(|(p, _)| *p).collect();
    let from = starts[starts.len() - 2];
    for cut in from..=d.log_bytes.len() {
        d.damage(&d.log_bytes[..cut]);
        // The last batch boundary at or before the cut.
        let good = starts
            .iter()
            .copied()
            .chain([d.log_bytes.len()])
            .filter(|&s| s <= cut)
            .max()
            .unwrap();
        d.check(good, &format!("the .log cut to {cut} bytes"));
    }
}

#[test]
fn a_flipped_byte_in_the_last_two_batches_drops_its_batch_and_all_after_it() {
    let d = Damaged::new(3);
    let batches = decode_all(&d.log_bytes);
    let starts: Vec<usize> = batches.iter().map(|(p, _)| *p).collect();
    let from = starts[starts.len() - 2];
    for at in from..d.log_bytes.len() {
        let mut bytes = d.log_bytes.clone();
        bytes[at] ^= 0x5A;
        d.damage(&bytes);
        let good = starts.iter().copied().filter(|&s| s <= at).max().unwrap();
        d.check(good, &format!("byte {at} of the .log flipped"));
    }
}

#[test]
fn garbage_or_a_repeated_batch_after_the_tail_is_cut() {
    let d = Damaged::new(4);
    let end = d.log_bytes.len();
    let mut garbage = d.log_bytes.clone();
    garbage.extend((0..500u32).map(|i| (i * 31 % 251) as u8));
    d.damage(&garbage);
    d.check(end, "500 bytes of garbage after the last batch");

    // A whole batch, checksum and all, that is not the next one: the last
    // batch written again, as a retry might.
    let (last_at, _) = *decode_all(&d.log_bytes).last().unwrap();
    let mut repeated = d.log_bytes.clone();
    repeated.extend_from_slice(&d.log_bytes[last_at..]);
    d.damage(&repeated);
    d.check(end, "the last batch written twice");

    // A segment whose first batch is bad is cut to nothing.
    let mut bytes = d.log_bytes.clone();
    bytes[0] ^= 1;
    d.damage(&bytes);
    d.check(0, "the first batch's base offset flipped");
}

#[test]
fn a_missing_or_wrong_index_of_the_active_segment_is_written_again() {
    let d = Damaged::new(5);
    assert!(!d.index_bytes.is_empty(), "the active segment has entries");
    fs::remove_file(&d.index_file).unwrap();
    d.check(d.log_bytes.len(), "the active index deleted");
    for wrong in [
        vec![],
        vec![0; 8],
        vec![1, 2, 3],
        d.index_bytes[..8].to_vec(),
    ] {
        d.damage(&d.log_bytes);
        fs::write(&d.index_file, &wrong).unwrap();
        d.check(d.log_bytes.len(), &format!("the active index as {wrong:?}"));
    }
}

#[test]
fn a_stale_index_of_an_older_segment_is_written_again_and_a_sound_one_is_trusted() {
    let d = Damaged::new(6);
    let disk = d.dir.disk();
    let log = Log::open(Arc::clone(&disk), "t-0", d.config).unwrap();
    let base = log.segments()[1];
    close(log);
    let path = d.dir.path().join(index_path("t-0", base));
    let good = fs::read(&path).unwrap();
    assert!(
        good.len() >= 16,
        "a sealed segment with two entries or more"
    );
    let size = fs::metadata(d.dir.path().join(log_path("t-0", base)))
        .unwrap()
        .len() as u32;
    let entry =
        |offset: u32, position: u32| [offset.to_be_bytes(), position.to_be_bytes()].concat();
    let swapped = [&good[8..16], &good[..8], &good[16..]].concat();
    let cases: Vec<(&str, Option<Vec<u8>>)> = vec![
        ("missing", None),
        ("5 bytes long", Some(good[..5].to_vec())),
        (
            "an entry past the end of the .log",
            Some([&good[..], &entry(1_000, size)].concat()),
        ),
        ("offsets that go back", Some(swapped)),
        (
            "positions that do not increase",
            Some(
                [
                    &good[..8],
                    &entry(u32::MAX, u32::from_be_bytes(good[4..8].try_into().unwrap())),
                ]
                .concat(),
            ),
        ),
    ];
    for (what, bytes) in cases {
        match &bytes {
            None => fs::remove_file(&path).unwrap(),
            Some(bytes) => fs::write(&path, bytes).unwrap(),
        }
        let log = Log::open(Arc::clone(&disk), "t-0", d.config).unwrap();
        assert_eq!(
            log.recovery(),
            &Recovery {
                truncated_bytes: 0,
                rebuilt_indexes: vec![base]
            },
            "an index {what}"
        );
        assert_eq!(
            fs::read(&path).unwrap(),
            good,
            "an index {what}, written again"
        );
        assert_eq!(read_all(&log, 0, 2_000), d.written);
    }
    // Fewer entries than the rule gives, but sound: trusted as it is.
    fs::write(&path, &good[..8]).unwrap();
    let log = Log::open(Arc::clone(&disk), "t-0", d.config).unwrap();
    assert_eq!(log.recovery(), &Recovery::default());
    assert_eq!(fs::read(&path).unwrap(), good[..8]);
    assert_eq!(read_all(&log, 0, 2_000), d.written);
}

#[test]
fn damage_in_an_older_segment_is_found_by_the_read_that_reaches_it() {
    let d = Damaged::new(7);
    let disk = d.dir.disk();
    let base = Log::open(Arc::clone(&disk), "t-0", d.config)
        .unwrap()
        .segments()[1];
    let path = d.dir.path().join(log_path("t-0", base));
    let mut bytes = fs::read(&path).unwrap();
    let batches = decode_all(&bytes);
    let (position, batch) = &batches[1];
    bytes[position + 40] ^= 0x5A;
    fs::write(&path, &bytes).unwrap();
    let log = Log::open(Arc::clone(&disk), "t-0", d.config).unwrap();
    assert_eq!(
        log.recovery(),
        &Recovery::default(),
        "older segments are trusted"
    );
    assert_eq!(log.next_offset(), d.written.len() as u64);
    match log.read(batch.base_offset(), 1) {
        Err(Error::Corrupt {
            path,
            position: at,
            error: DecodeError::BadCrc { .. },
        }) => {
            assert_eq!(path, log_path("t-0", base));
            assert_eq!(at, *position as u64);
        }
        other => panic!("a read of a damaged batch: {other:?}"),
    }
    // What lies before it still reads.
    assert_eq!(
        log.read(base, 1).unwrap()[0],
        batches[0].1,
        "the batch before the damaged one"
    );
}

/// Appends one record at a time and answers the syncs each made.
fn syncs_per_append(
    flush: Flush,
    segment_bytes: u64,
    appends: usize,
) -> (Vec<Vec<String>>, Log, TempDir) {
    let dir = TempDir::new("flush");
    let counting = Counting::new(dir.disk());
    let storage: Arc<dyn Storage> = counting.clone();
    let mut log = Log::open(storage, "f-0", config(segment_bytes, 4096, flush)).unwrap();
    counting.take_syncs();
    let mut syncs = Vec::new();
    for i in 0..appends {
        log.append(&[Record::new(i as i64, "k", vec![1; 60])])
            .unwrap();
        syncs.push(counting.take_syncs());
    }
    (syncs, log, dir)
}

fn pair(base: u64) -> Vec<String> {
    vec![log_path("f-0", base), index_path("f-0", base)]
}

#[test]
fn every_append_syncs_the_log_and_then_the_index() {
    let (syncs, ..) = syncs_per_append(Flush::EveryAppend, 1 << 20, 5);
    for (i, s) in syncs.iter().enumerate() {
        assert_eq!(s, &pair(0), "append {i}");
    }
}

#[test]
fn every_n_appends_sync_once_and_never_syncs_none() {
    let (syncs, ..) = syncs_per_append(Flush::Every(3), 1 << 20, 9);
    for (i, s) in syncs.iter().enumerate() {
        let want = if i % 3 == 2 { pair(0) } else { vec![] };
        assert_eq!(s, &want, "append {i} with a flush every 3");
    }
    let (syncs, ..) = syncs_per_append(Flush::Never, 1 << 20, 9);
    assert!(syncs.iter().all(Vec::is_empty), "never: {syncs:?}");
}

#[test]
fn a_flush_when_asked_restarts_the_count() {
    let dir = TempDir::new("flush-now");
    let counting = Counting::new(dir.disk());
    let storage: Arc<dyn Storage> = counting.clone();
    let mut log = Log::open(storage, "f-0", config(1 << 20, 4096, Flush::Every(3))).unwrap();
    counting.take_syncs();
    let record = [Record::new(0, "k", "v")];
    log.append(&record).unwrap();
    log.append(&record).unwrap();
    log.flush().unwrap();
    assert_eq!(
        counting.take_syncs(),
        pair(0),
        "a flush syncs the .log and the .index"
    );
    log.append(&record).unwrap();
    log.append(&record).unwrap();
    assert_eq!(counting.take_syncs(), Vec::<String>::new());
    log.append(&record).unwrap();
    assert_eq!(
        counting.take_syncs(),
        pair(0),
        "three appends after the flush"
    );
}

#[test]
fn a_roll_flushes_the_segment_it_closes_whatever_the_policy() {
    // Each append is a batch of 33 + 20 + 1 + 60 = 114 bytes: four fit in
    // 500, and the fifth starts a segment.
    let (syncs, log, _dir) = syncs_per_append(Flush::Never, 500, 9);
    assert_eq!(log.segments(), [0, 4, 8]);
    for (i, s) in syncs.iter().enumerate() {
        let want = match i {
            4 => pair(0),
            8 => pair(4),
            _ => vec![],
        };
        assert_eq!(s, &want, "append {i}, never flushing");
    }
    let (syncs, ..) = syncs_per_append(Flush::EveryAppend, 500, 5);
    assert_eq!(
        syncs[4],
        [pair(0), pair(4)].concat(),
        "the roll, then the append"
    );
    // The roll's flush restarts the count of every 3.
    let (syncs, ..) = syncs_per_append(Flush::Every(3), 500, 9);
    for (i, s) in syncs.iter().enumerate() {
        let want = match i {
            2 => pair(0),
            4 => pair(0),
            6 => pair(4),
            8 => pair(4),
            _ => vec![],
        };
        assert_eq!(s, &want, "append {i}, a flush every 3");
    }
}
