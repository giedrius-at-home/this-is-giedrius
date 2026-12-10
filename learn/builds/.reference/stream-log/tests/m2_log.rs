//! Milestone 2: the storage, and a segmented log with a sparse index.
//!
//! Run with `cargo test --test m2_log`.
//!
//! The tests work out by the rules of `src/log.rs` where each segment
//! must start, how long each `.log` is and what each `.index` holds, and
//! compare the files themselves. Then they read every offset through a
//! storage that counts the bytes read from `.log` files, and hold the
//! log to the bound the index gives.

mod common;

use std::fs;
use std::io::ErrorKind;
use std::sync::Arc;

use common::{Counting, TempDir, read_all, varied};
use stream_log::{
    Batch, Error, Flush, HEADER_LEN, Log, LogConfig, MAX_BATCH_BYTES, Record, Storage, index_path,
    log_path,
};

fn config(segment_bytes: u64, index_interval_bytes: u64) -> LogConfig {
    LogConfig {
        segment_bytes,
        index_interval_bytes,
        flush: Flush::Never,
    }
}

/// The bytes of a batch of these records, from the layout.
fn batch_len(records: &[Record]) -> u64 {
    (HEADER_LEN + records.iter().map(Record::encoded_len).sum::<usize>()) as u64
}

/// A segment as the rules of `src/log.rs` make it.
#[derive(Debug)]
struct Model {
    base: u64,
    size: u64,
    index: Vec<u8>,
    since: u64,
}

/// The segments that appending `batches` in turn to a new log must make.
fn model(batches: &[Vec<Record>], config: LogConfig) -> Vec<Model> {
    let mut segments = vec![Model {
        base: 0,
        size: 0,
        index: Vec::new(),
        since: 0,
    }];
    let mut next = 0u64;
    for batch in batches {
        let len = batch_len(batch);
        let last = segments.last().unwrap();
        if last.size > 0 && last.size + len > config.segment_bytes {
            segments.push(Model {
                base: next,
                size: 0,
                index: Vec::new(),
                since: 0,
            });
        }
        let segment = segments.last_mut().unwrap();
        if segment.since > config.index_interval_bytes {
            segment
                .index
                .extend(((next - segment.base) as u32).to_be_bytes());
            segment.index.extend((segment.size as u32).to_be_bytes());
            segment.since = 0;
        }
        segment.since += len;
        segment.size += len;
        next += batch.len() as u64;
    }
    segments
}

/// `varied` records cut into batches of 1 to 12 records.
fn batches(records: usize, seed: u64) -> Vec<Vec<Record>> {
    let mut all = varied(records, seed);
    let mut out = Vec::new();
    let mut n = 0;
    while !all.is_empty() {
        let take = (1 + n * 5 % 12).min(all.len());
        out.push(all.drain(..take).collect());
        n += 1;
    }
    out
}

fn fill(log: &mut Log, batches: &[Vec<Record>]) -> Vec<(u64, Record)> {
    let mut written = Vec::new();
    for batch in batches {
        let next = log.next_offset();
        assert_eq!(
            log.append(batch).expect("an append"),
            next,
            "an append answers the offset of its first record"
        );
        for (i, record) in batch.iter().enumerate() {
            written.push((next + i as u64, record.clone()));
        }
        assert_eq!(log.next_offset(), next + batch.len() as u64);
    }
    written
}

#[test]
fn the_disk_storage_keeps_files_under_its_root() {
    let dir = TempDir::new("disk");
    let disk = dir.disk();
    assert_eq!(disk.list("").unwrap(), Vec::<String>::new());
    assert_eq!(disk.list("nowhere").unwrap(), Vec::<String>::new());
    assert_eq!(disk.len("a/b.log").unwrap_err().kind(), ErrorKind::NotFound);

    disk.append("a/b.log", b"hello ").unwrap();
    disk.append("a/b.log", b"world").unwrap();
    assert_eq!(
        fs::read(dir.path().join("a/b.log")).unwrap(),
        b"hello world"
    );
    assert_eq!(disk.len("a/b.log").unwrap(), 11);
    let mut buf = [0; 5];
    assert_eq!(disk.read_at("a/b.log", 6, &mut buf).unwrap(), 5);
    assert_eq!(&buf, b"world");
    let mut buf = [0; 8];
    assert_eq!(
        disk.read_at("a/b.log", 6, &mut buf).unwrap(),
        5,
        "a read past the end answers what there is"
    );
    assert_eq!(disk.read_at("a/b.log", 11, &mut buf).unwrap(), 0);
    assert_eq!(disk.read_all("a/b.log").unwrap(), b"hello world");

    disk.write("a/c.tmp", b"new").unwrap();
    disk.write("a/c.tmp", b"newer").unwrap();
    assert_eq!(disk.read_all("a/c.tmp").unwrap(), b"newer");
    disk.write("a/deep/d", b"").unwrap();
    assert_eq!(
        disk.list("a").unwrap(),
        ["b.log", "c.tmp"],
        "files only, sorted"
    );

    disk.truncate("a/b.log", 5).unwrap();
    assert_eq!(disk.read_all("a/b.log").unwrap(), b"hello");
    disk.append("a/b.log", b"!").unwrap();
    assert_eq!(disk.read_all("a/b.log").unwrap(), b"hello!");
    disk.sync("a/b.log").unwrap();

    disk.rename("a/c.tmp", "a/b.log").unwrap();
    assert_eq!(disk.read_all("a/b.log").unwrap(), b"newer");
    assert_eq!(disk.list("a").unwrap(), ["b.log"]);
    disk.append("a/b.log", b"+").unwrap();
    assert_eq!(disk.read_all("a/b.log").unwrap(), b"newer+");

    disk.remove("a/b.log").unwrap();
    assert_eq!(disk.list("a").unwrap(), Vec::<String>::new());
    assert!(disk.remove("a/b.log").is_err());
}

#[test]
fn a_segments_files_are_named_by_its_base_offset_in_twenty_digits() {
    assert_eq!(
        log_path("checkins-0", 1637),
        "checkins-0/00000000000000001637.log"
    );
    assert_eq!(
        index_path("checkins-0", 1637),
        "checkins-0/00000000000000001637.index"
    );
    assert_eq!(log_path("x", u64::MAX), "x/18446744073709551615.log");
}

#[test]
fn a_new_log_has_one_empty_segment() {
    let dir = TempDir::new("new");
    let log = Log::open(dir.disk(), "t-0", LogConfig::default()).unwrap();
    assert_eq!(log.segments(), [0]);
    assert_eq!((log.start_offset(), log.next_offset()), (0, 0));
    assert_eq!(log.size_bytes(), 0);
    assert_eq!(
        dir.disk().list("t-0").unwrap(),
        ["00000000000000000000.index", "00000000000000000000.log"]
    );
    assert_eq!(log.read(0, 1000).unwrap(), Vec::<Batch>::new());
    assert_eq!(
        LogConfig::default(),
        LogConfig {
            segment_bytes: 1 << 20,
            index_interval_bytes: 4096,
            flush: Flush::Never
        }
    );
}

#[test]
fn appends_get_the_next_offsets_and_read_back_whole() {
    let dir = TempDir::new("append");
    let mut log = Log::open(dir.disk(), "t-0", config(1 << 20, 4096)).unwrap();
    let batches = batches(300, 1);
    let written = fill(&mut log, &batches);
    assert_eq!(read_all(&log, 0, 1 << 20), written);
    assert_eq!(read_all(&log, 0, 1), written, "one batch at a time");
    // Each batch on disk is the encoding of its records at its offsets.
    let bytes = fs::read(dir.path().join(log_path("t-0", 0))).unwrap();
    let mut at = 0;
    let mut next = 0;
    for batch in &batches {
        let (got, len) = Batch::decode(&bytes[at..]).unwrap();
        assert_eq!(got, Batch::new(next, batch.clone()));
        at += len;
        next += batch.len() as u64;
    }
    assert_eq!(
        at,
        bytes.len(),
        "the .log holds the batches and nothing else"
    );
    assert_eq!(log.size_bytes(), bytes.len() as u64);
}

#[test]
fn segments_roll_when_the_next_batch_would_not_fit() {
    for (segment_bytes, seed) in [(2_000, 2), (5_000, 3), (700, 4), (60_000, 5)] {
        let dir = TempDir::new("roll");
        let config = config(segment_bytes, 512);
        let mut log = Log::open(dir.disk(), "t-3", config).unwrap();
        let batches = batches(400, seed);
        let written = fill(&mut log, &batches);
        let want = model(&batches, config);
        let bases: Vec<u64> = want.iter().map(|m| m.base).collect();
        assert_eq!(
            log.segments(),
            bases,
            "segments of {segment_bytes} bytes: a new one when the active one is not empty \
             and the batch would take it over"
        );
        let mut files = Vec::new();
        for m in &want {
            files.push(format!("{:020}.index", m.base));
            files.push(format!("{:020}.log", m.base));
            assert_eq!(
                fs::metadata(dir.path().join(log_path("t-3", m.base)))
                    .unwrap()
                    .len(),
                m.size,
                "the .log of segment {}",
                m.base
            );
        }
        files.sort();
        assert_eq!(dir.disk().list("t-3").unwrap(), files);
        assert_eq!(log.size_bytes(), want.iter().map(|m| m.size).sum::<u64>());
        assert_eq!(read_all(&log, 0, 3_000), written);
    }
}

#[test]
fn a_batch_that_fills_a_segment_exactly_still_goes_in_it() {
    let batch = vec![Record::new(1, "station", "a check-in"); 3];
    let len = batch_len(&batch);
    let dir = TempDir::new("exact");
    let mut log = Log::open(dir.disk(), "t-4", config(3 * len, 1 << 20)).unwrap();
    for _ in 0..3 {
        log.append(&batch).unwrap();
    }
    assert_eq!(
        log.segments(),
        [0],
        "three batches fill the segment to the byte"
    );
    log.append(&batch).unwrap();
    assert_eq!(log.segments(), [0, 9], "the fourth would take it over");
}

#[test]
fn a_batch_larger_than_a_segment_has_one_of_its_own() {
    let dir = TempDir::new("large");
    let mut log = Log::open(dir.disk(), "t-0", config(100, 4096)).unwrap();
    let big = vec![Record::new(1, "k", vec![7; 500])];
    let small = vec![Record::new(2, "k", "v")];
    fill(
        &mut log,
        &[small.clone(), big.clone(), big.clone(), small.clone()],
    );
    assert_eq!(log.segments(), [0, 1, 2, 3]);
    assert_eq!(log.read(2, 1).unwrap(), vec![Batch::new(2, big)]);
}

#[test]
fn the_index_follows_kafkas_rule_to_the_byte() {
    for (interval, seed) in [(0, 6), (100, 7), (1_000, 8), (4_096, 9), (1 << 30, 10)] {
        let dir = TempDir::new("index");
        let config = config(20_000, interval);
        let mut log = Log::open(dir.disk(), "t-1", config).unwrap();
        let batches = batches(600, seed);
        fill(&mut log, &batches);
        for m in model(&batches, config) {
            let index = fs::read(dir.path().join(index_path("t-1", m.base))).unwrap();
            assert_eq!(
                index, m.index,
                "the index of segment {} with an interval of {interval}: an entry for a batch \
                 when more than the interval was appended since the last one",
                m.base
            );
        }
    }
}

#[test]
fn a_read_answers_whole_batches_up_to_max_bytes() {
    let dir = TempDir::new("max");
    let mut log = Log::open(dir.disk(), "t-0", config(1 << 20, 4096)).unwrap();
    let batches: Vec<Vec<Record>> = (0..6)
        .map(|b| {
            (0..3)
                .map(|r| Record::new(b * 10 + r, "k", vec![b as u8; 50]))
                .collect()
        })
        .collect();
    fill(&mut log, &batches);
    let len = batch_len(&batches[0]);
    // From inside the second batch: the whole of it, records 3 to 5.
    let got = log.read(4, 0).unwrap();
    assert_eq!(
        got,
        vec![Batch::new(3, batches[1].clone())],
        "at least one batch, whole"
    );
    let got = log.read(4, len * 3 - 1).unwrap();
    assert_eq!(got.len(), 2, "two batches fit in three less a byte");
    let got = log.read(4, len * 3).unwrap();
    assert_eq!(got.len(), 3);
    assert_eq!(got[2], Batch::new(9, batches[3].clone()));
    let got = log.read(0, u64::MAX).unwrap();
    assert_eq!(got.len(), 6);
}

#[test]
fn a_read_stays_in_one_segment() {
    let dir = TempDir::new("one-segment");
    let mut log = Log::open(dir.disk(), "t-0", config(300, 4096)).unwrap();
    let batches: Vec<Vec<Record>> = (0..8)
        .map(|b| vec![Record::new(b, "k", vec![b as u8; 50])])
        .collect();
    fill(&mut log, &batches);
    let bases = log.segments();
    assert!(bases.len() > 2);
    let got = log.read(0, u64::MAX).unwrap();
    let last = got.last().unwrap().last_offset();
    assert_eq!(last + 1, bases[1], "a read ends at the end of its segment");
}

#[test]
fn reading_at_the_end_answers_nothing_and_past_it_is_out_of_range() {
    let dir = TempDir::new("end");
    let mut log = Log::open(dir.disk(), "t-0", LogConfig::default()).unwrap();
    fill(&mut log, &batches(20, 11));
    assert_eq!(log.read(20, 1000).unwrap(), Vec::<Batch>::new());
    for from in [21, 1000, u64::MAX] {
        match log.read(from, 1000) {
            Err(Error::OffsetOutOfRange { offset, start, end }) => {
                assert_eq!((offset, start, end), (from, 0, 20));
            }
            other => panic!("a read at {from} of a log of 20 records: {other:?}"),
        }
    }
}

#[test]
fn a_read_scans_no_more_than_the_index_allows() {
    for (interval, segment_bytes) in [(4_096, 200_000), (512, 200_000), (0, 30_000)] {
        let dir = TempDir::new("bound");
        let counting = Counting::new(dir.disk());
        let storage: Arc<dyn Storage> = counting.clone();
        let mut log = Log::open(storage, "t-0", config(segment_bytes, interval)).unwrap();
        // Small batches, so that the scan has many to pass.
        let small: Vec<Vec<Record>> = varied(1_500, 12).into_iter().map(|r| vec![r]).collect();
        fill(&mut log, &small);
        assert!(log.size_bytes() > 100_000);
        for max_bytes in [1, 2_000] {
            for from in 0..log.next_offset() {
                counting.take_log_bytes();
                let got = log.read(from, max_bytes).unwrap();
                let read = counting.take_log_bytes();
                let returned: u64 = got.iter().map(|b| b.encoded_len() as u64).sum();
                let bound = interval + returned + HEADER_LEN as u64 * (got.len() as u64 + 1);
                assert!(
                    read <= bound,
                    "a read at {from} (interval {interval}, max {max_bytes}) read {read} bytes \
                     of .log for {returned} bytes of {} batches: at most {bound}",
                    got.len()
                );
                assert!(got[0].base_offset() <= from && got[0].last_offset() >= from);
            }
        }
    }
}

#[test]
fn empty_and_oversized_appends_write_nothing() {
    let dir = TempDir::new("refused");
    let mut log = Log::open(dir.disk(), "t-0", LogConfig::default()).unwrap();
    fill(&mut log, &batches(10, 13));
    let size = log.size_bytes();
    assert!(matches!(log.append(&[]), Err(Error::EmptyBatch)));
    let huge = vec![Record::new(0, "k", vec![0; MAX_BATCH_BYTES])];
    match log.append(&huge) {
        Err(Error::TooLarge { bytes }) => assert_eq!(bytes, batch_len(&huge)),
        other => panic!("a batch over 1 MiB: {other:?}"),
    }
    // Exactly the largest batch is allowed.
    let value = MAX_BATCH_BYTES - HEADER_LEN - 20 - 1;
    let largest = vec![Record::new(0, "k", vec![0; value])];
    assert_eq!(batch_len(&largest), MAX_BATCH_BYTES as u64);
    assert_eq!((log.size_bytes(), log.next_offset()), (size, 10));
    assert_eq!(log.append(&largest).unwrap(), 10);
}

#[test]
fn a_log_opened_again_reads_the_same() {
    let dir = TempDir::new("reopen");
    let config = config(3_000, 600);
    let written = {
        let mut log = Log::open(dir.disk(), "t-0", config).unwrap();
        fill(&mut log, &batches(500, 14))
    };
    let mut log = Log::open(dir.disk(), "t-0", config).unwrap();
    assert_eq!(log.next_offset(), written.len() as u64);
    assert_eq!(read_all(&log, 0, 5_000), written);
    assert_eq!(read_all(&log, 123, 5_000), written[123..]);
    let more = batches(40, 15);
    let mut all = written.clone();
    all.extend(fill(&mut log, &more));
    assert_eq!(read_all(&log, 0, 5_000), all);
}
