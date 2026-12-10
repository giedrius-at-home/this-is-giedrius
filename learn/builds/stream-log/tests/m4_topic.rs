//! Milestone 4: topics, retention and compaction.
//!
//! Run with `cargo test --test m4_topic`.
//!
//! The partitioner is Kafka's, checked against Kafka's own test vectors.
//! Retention and compaction are held to the rules of `src/log.rs`,
//! worked out here the plainest way, record by record and segment by
//! segment, with the time always given and never read from a clock.

mod common;

use std::collections::HashMap;
use std::fs;

use common::{Rng, TempDir, keyed, read_all};
use stream_log::{
    Batch, Error, Flush, Log, LogConfig, Record, Recovery, Topic, TopicConfig, index_path,
    log_path, murmur2, partition_for,
};

const DAY: i64 = 86_400_000;

fn config(segment_bytes: u64) -> LogConfig {
    LogConfig {
        segment_bytes,
        index_interval_bytes: 200,
        flush: Flush::Never,
    }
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

/// The batches of a `.log` file.
fn decode_all(bytes: &[u8]) -> Vec<Batch> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let (batch, len) = Batch::decode(&bytes[at..]).expect("a whole batch");
        out.push(batch);
        at += len;
    }
    out
}

#[test]
fn the_hash_is_kafkas_murmur2() {
    // Kafka's UtilsTest.testMurmur2.
    for (key, want) in [
        (&b"21"[..], -973_932_308),
        (b"foobar", -790_332_482),
        (b"a-little-bit-long-string", -985_981_536),
        (b"a-little-bit-longer-string", -1_486_304_829),
        (
            b"lkjh234lh9fiuh90y23oiuhsafujhadof229phr9h19h89h8",
            -58_897_971,
        ),
        (b"abc", 479_470_107),
    ] {
        assert_eq!(
            murmur2(key),
            want,
            "murmur2 of {:?}",
            String::from_utf8_lossy(key)
        );
    }
    // The lesson's examples.
    assert_eq!(murmur2(b"card-1001"), -1_305_194_246);
    assert_eq!(murmur2(b"card-1004"), -594_962_833);
    assert_eq!(partition_for(b"foobar", 6), 0);
    assert_eq!(partition_for(b"card-1001", 6), 0);
    assert_eq!(partition_for(b"card-1004", 6), 1);
    // The sign bit is cleared, not the absolute value taken.
    let h = murmur2(b"abc");
    assert_eq!(partition_for(b"abc", 7), (h & 0x7fff_ffff) as u32 % 7);
    let negative = murmur2(b"21");
    assert_eq!(
        partition_for(b"21", 1000),
        (negative & 0x7fff_ffff) as u32 % 1000
    );
    assert_ne!(
        partition_for(b"21", 1000),
        negative.unsigned_abs() % 1000,
        "toPositive is not abs"
    );
}

#[test]
fn a_topic_has_a_folder_for_each_partition() {
    let dir = TempDir::new("topic");
    let topic = Topic::open(
        dir.disk(),
        "checkins",
        TopicConfig {
            partitions: 3,
            ..TopicConfig::default()
        },
    )
    .unwrap();
    assert_eq!(topic.name(), "checkins");
    assert_eq!(topic.partitions(), 3);
    for p in 0..3 {
        assert_eq!(
            dir.disk().list(&format!("checkins-{p}")).unwrap(),
            ["00000000000000000000.index", "00000000000000000000.log"]
        );
        assert_eq!(topic.log(p).next_offset(), 0);
    }
    let default = TopicConfig::default();
    assert_eq!(default.partitions, 1);
    assert_eq!(default.log, LogConfig::default());
    assert_eq!(
        (default.retention_ms, default.retention_bytes),
        (None, None)
    );
    assert!(!default.compact);
    assert_eq!(default.delete_retention_ms, DAY);
}

#[test]
fn keyed_records_go_where_their_hash_says_in_one_batch_per_partition_per_send() {
    let dir = TempDir::new("send");
    let mut topic = Topic::open(
        dir.disk(),
        "checkins",
        TopicConfig {
            partitions: 5,
            ..TopicConfig::default()
        },
    )
    .unwrap();
    let mut sent: Vec<Vec<(u64, Record)>> = vec![Vec::new(); 5];
    let mut batches = [0; 5];
    for round in 0..4 {
        let records = keyed(60, 25, round * 100_000, round as u64 + 1);
        let placed = topic.send(records.clone()).unwrap();
        assert_eq!(placed.len(), records.len());
        let mut touched = [false; 5];
        for (record, (p, offset)) in records.into_iter().zip(placed) {
            let key = record.key.clone().unwrap();
            assert_eq!(p, partition_for(&key, 5), "the partition of {key:?}");
            let want = sent[p as usize].len() as u64;
            assert_eq!(offset, want, "offsets follow the order of the send");
            sent[p as usize].push((offset, record));
            touched[p as usize] = true;
        }
        for p in 0..5 {
            batches[p] += usize::from(touched[p]);
        }
    }
    for p in 0..5u32 {
        assert_eq!(read_all(topic.log(p), 0, 1 << 20), sent[p as usize]);
        let got = topic.read(p, 0, u64::MAX).unwrap();
        assert_eq!(
            got.len(),
            batches[p as usize],
            "partition {p}: one batch for each send that had records for it"
        );
    }
}

#[test]
fn records_without_a_key_go_round_the_partitions() {
    let dir = TempDir::new("round");
    let mut topic = Topic::open(
        dir.disk(),
        "t",
        TopicConfig {
            partitions: 3,
            ..TopicConfig::default()
        },
    )
    .unwrap();
    let keyed_p = partition_for(b"k", 3);
    let placed = topic
        .send(vec![
            Record::keyless(1, "a"),
            Record::keyless(2, "b"),
            Record::new(3, "k", "c"),
            Record::keyless(4, "d"),
        ])
        .unwrap();
    let parts: Vec<u32> = placed.iter().map(|(p, _)| *p).collect();
    assert_eq!(parts, [0, 1, keyed_p, 2]);
    let placed = topic
        .send(vec![Record::keyless(5, "e"), Record::keyless(6, "f")])
        .unwrap();
    let parts: Vec<u32> = placed.iter().map(|(p, _)| *p).collect();
    assert_eq!(parts, [0, 1], "the turn carries on across sends");
}

/// A log of `segments` sealed segments of one batch each, and an active
/// one, the batches' timestamps given.
fn log_of(dir: &TempDir, timestamps: &[i64]) -> (Log, Vec<(u64, Record)>) {
    // Each batch is 33 + 4 × (20 + 2 + 40) = 281 bytes: one a segment.
    let mut log = Log::open(dir.disk(), "r-0", config(300)).unwrap();
    let batches: Vec<Vec<Record>> = timestamps
        .iter()
        .map(|&t| {
            (0..4)
                .map(|i| Record::new(t - i, "kk", vec![9; 40]))
                .collect()
        })
        .collect();
    let written = fill(&mut log, &batches);
    assert_eq!(log.segments().len(), timestamps.len());
    (log, written)
}

#[test]
fn retention_by_size_deletes_the_oldest_segments_while_the_rest_is_enough() {
    for (limit, deleted) in [
        (0u64, 4usize),
        (281, 4),
        (282, 3),
        (281 * 3, 2),
        (281 * 4, 1),
        (281 * 4 + 1, 0),
        (u64::MAX, 0),
    ] {
        let dir = TempDir::new("size");
        let (mut log, written) = log_of(&dir, &[10, 20, 30, 40, 50]);
        let bases = log.segments();
        let gone = log.delete_old(0, None, Some(limit)).unwrap();
        assert_eq!(
            gone,
            bases[..deleted],
            "a limit of {limit} bytes: the oldest go while the rest holds at least the limit, \
             and never the active segment"
        );
        assert_eq!(log.segments(), bases[deleted..]);
        assert_eq!(log.start_offset(), bases[deleted]);
        assert_eq!(log.size_bytes(), 281 * (5 - deleted as u64));
        for base in &bases[..deleted] {
            assert!(!dir.path().join(log_path("r-0", *base)).exists());
            assert!(!dir.path().join(index_path("r-0", *base)).exists());
        }
        let start = log.start_offset();
        assert_eq!(
            read_all(&log, start, 1000),
            written[start as usize..],
            "what is left reads as before"
        );
        if start > 0 {
            match log.read(start - 1, 1000) {
                Err(Error::OffsetOutOfRange {
                    offset,
                    start: s,
                    end,
                }) => {
                    assert_eq!((offset, s, end), (start - 1, start, 20));
                }
                other => panic!("a read below the start: {other:?}"),
            }
        }
    }
}

#[test]
fn retention_by_age_goes_by_each_segments_newest_record_and_stops_at_the_first_kept() {
    let dir = TempDir::new("age");
    // The newest record of each segment: 1 000, 5 000, 2 000, 9 000, and
    // the active one 20 000.
    let (mut log, _) = log_of(&dir, &[1_000, 5_000, 2_000, 9_000, 20_000]);
    let bases = log.segments();
    assert_eq!(
        log.delete_old(6_000, Some(5_000), None).unwrap(),
        Vec::<u64>::new(),
        "6 000 − 1 000 is not over 5 000"
    );
    assert_eq!(
        log.delete_old(6_001, Some(5_000), None).unwrap(),
        bases[..1],
        "the second segment is newer than retention, so the third, older, stays too"
    );
    assert_eq!(
        log.delete_old(10_001, Some(5_000), None).unwrap(),
        bases[1..3]
    );
    assert_eq!(
        log.delete_old(1_000_000, Some(5_000), None).unwrap(),
        bases[3..4],
        "never the active segment"
    );
    assert_eq!(log.segments(), bases[4..]);
    assert_eq!(
        log.delete_old(i64::MAX, None, None).unwrap(),
        Vec::<u64>::new()
    );
}

#[test]
fn a_topic_cleans_every_partition_by_its_configuration() {
    let dir = TempDir::new("clean");
    let mut topic = Topic::open(
        dir.disk(),
        "t",
        TopicConfig {
            partitions: 2,
            log: config(300),
            retention_ms: Some(DAY),
            retention_bytes: None,
            compact: false,
            delete_retention_ms: DAY,
        },
    )
    .unwrap();
    for day in 0..6 {
        let records: Vec<Record> = (0..8)
            .map(|i| Record::new(day * DAY + i, format!("k{i}"), vec![1; 40]))
            .collect();
        topic.send(records).unwrap();
    }
    let before: Vec<usize> = (0..2).map(|p| topic.log(p).segments().len()).collect();
    assert!(before.iter().all(|&n| n >= 4));
    topic.clean(5 * DAY + 10).unwrap();
    for p in 0..2 {
        let log = topic.log(p);
        let start = log.start_offset();
        let first = log.read(start, 1).unwrap();
        assert!(
            5 * DAY + 10 - first[0].max_timestamp() <= DAY,
            "partition {p}: what is left is newer than a day, or the active segment"
        );
        assert!(log.segments().len() < before[p as usize]);
    }
}

/// What compaction keeps of `written`, a log whose active segment starts
/// at `active`, at time `now`.
fn kept(
    written: &[(u64, Record)],
    active: u64,
    now: i64,
    delete_retention: i64,
) -> Vec<(u64, Record)> {
    let mut last: HashMap<&[u8], u64> = HashMap::new();
    for (offset, record) in written {
        if let (true, Some(key)) = (*offset < active, &record.key) {
            last.insert(key, *offset);
        }
    }
    written
        .iter()
        .filter(|(offset, record)| {
            *offset >= active
                || match &record.key {
                    None => true,
                    Some(key) => {
                        last[&key[..]] == *offset
                            && !(record.value.is_none()
                                && now - record.timestamp > delete_retention)
                    }
                }
        })
        .cloned()
        .collect()
}

/// Records of 12 keys, with tombstones and records without a key.
fn compactable(n: usize, seed: u64) -> Vec<Vec<Record>> {
    let mut rng = Rng::new(seed);
    let mut batches = Vec::new();
    let mut i = 0;
    while i < n {
        let size = 1 + rng.below(5) as usize;
        let batch = (0..size)
            .map(|j| {
                let t = (i + j) as i64 * 1_000;
                match rng.below(10) {
                    0 => Record::tombstone(t, format!("card-{}", rng.below(12))),
                    1 => Record::keyless(t, "no key"),
                    _ => Record::new(
                        t,
                        format!("card-{}", rng.below(12)),
                        format!("balance {}", i + j),
                    ),
                }
            })
            .collect();
        batches.push(batch);
        i += size;
    }
    batches
}

#[test]
fn compaction_keeps_the_last_record_of_each_key_at_its_offset() {
    for (seed, now, delete_retention) in [(1, 0, DAY), (2, 150_000, 100_000), (3, 10 * DAY, DAY)] {
        let dir = TempDir::new("compact");
        let config = config(1_500);
        let mut log = Log::open(dir.disk(), "c-0", config).unwrap();
        let written = fill(&mut log, &compactable(300, seed));
        let bases = log.segments();
        assert!(bases.len() >= 5);
        let active = *bases.last().unwrap();
        let originals: Vec<Vec<Batch>> = bases
            .iter()
            .map(|b| decode_all(&fs::read(dir.path().join(log_path("c-0", *b))).unwrap()))
            .collect();
        let active_bytes = fs::read(dir.path().join(log_path("c-0", active))).unwrap();

        log.compact(now, delete_retention).unwrap();
        let want = kept(&written, active, now, delete_retention);
        assert!(want.len() < written.len());
        assert_eq!(
            read_all(&log, 0, 1_000),
            want,
            "seed {seed}: the records kept"
        );
        assert_eq!(log.segments(), bases, "segments keep their names");
        assert_eq!(
            fs::read(dir.path().join(log_path("c-0", active))).unwrap(),
            active_bytes,
            "the active segment is not touched"
        );
        // Each sealed segment holds its batches with what they have left,
        // and an index by the rule.
        let keep: std::collections::HashSet<u64> = want.iter().map(|(o, _)| *o).collect();
        for (at, base) in bases[..bases.len() - 1].iter().enumerate() {
            let mut bytes = Vec::new();
            let mut index = Vec::new();
            let mut since = 0;
            for batch in &originals[at] {
                let records: Vec<(u64, Record)> = batch
                    .records
                    .iter()
                    .filter(|(o, _)| keep.contains(o))
                    .cloned()
                    .collect();
                if records.is_empty() {
                    continue;
                }
                let batch = Batch { records };
                if since > config.index_interval_bytes {
                    index.extend(((batch.base_offset() - base) as u32).to_be_bytes());
                    index.extend((bytes.len() as u32).to_be_bytes());
                    since = 0;
                }
                let encoded = batch.encode();
                since += encoded.len() as u64;
                bytes.extend(encoded);
            }
            assert_eq!(
                fs::read(dir.path().join(log_path("c-0", *base))).unwrap(),
                bytes,
                "seed {seed}: segment {base} after compaction"
            );
            assert_eq!(
                fs::read(dir.path().join(index_path("c-0", *base))).unwrap(),
                index,
                "seed {seed}: the index of segment {base}"
            );
        }
        assert_eq!(
            dir.disk().list("c-0").unwrap().len(),
            bases.len() * 2,
            "no file left over"
        );
        // A reader at any offset goes on from there: offsets never change.
        for from in 0..log.next_offset() {
            let rest: Vec<(u64, Record)> =
                want.iter().filter(|(o, _)| *o >= from).cloned().collect();
            assert_eq!(
                read_all(&log, from, 300),
                rest,
                "seed {seed}: a reader at {from}"
            );
        }
        // And it opens again as it is.
        let again = Log::open(dir.disk(), "c-0", config).unwrap();
        assert_eq!(again.recovery(), &Recovery::default());
        assert_eq!(read_all(&again, 0, 1_000), want);
    }
}

#[test]
fn the_lessons_compacted_topic_keeps_nine_and_then_its_tombstone_goes() {
    // The topic of the lesson on the log: balances by card, four segments
    // of four records, the last one active.
    let log_records: [(char, Option<&str>); 16] = [
        ('A', Some("10")),
        ('B', Some("5")),
        ('C', Some("20")),
        ('A', Some("8")),
        ('D', Some("15")),
        ('B', None),
        ('C', Some("18")),
        ('E', Some("30")),
        ('A', Some("6")),
        ('D', Some("12")),
        ('C', None),
        ('B', Some("4")),
        ('A', Some("3")),
        ('E', Some("25")),
        ('D', None),
        ('C', Some("9")),
    ];
    let dir = TempDir::new("lesson");
    let mut log = Log::open(dir.disk(), "cards-0", config(130)).unwrap();
    for chunk in log_records.chunks(4) {
        let batch: Vec<Record> = chunk
            .iter()
            .map(|(key, value)| Record {
                timestamp: 0,
                key: Some(key.to_string().into_bytes()),
                value: value.map(|v| v.as_bytes().to_vec()),
            })
            .collect();
        log.append(&batch).unwrap();
    }
    assert_eq!(log.segments(), [0, 4, 8, 12]);
    log.compact(1_000, DAY).unwrap();
    let offsets: Vec<u64> = read_all(&log, 0, 1_000).iter().map(|(o, _)| *o).collect();
    assert_eq!(
        offsets,
        [7, 8, 9, 10, 11, 12, 13, 14, 15],
        "E at 7, A at 8, D at 9, C's tombstone at 10, B at 11, and the active segment"
    );
    // A day later the tombstone goes too.
    log.compact(DAY + 1_001, DAY).unwrap();
    let offsets: Vec<u64> = read_all(&log, 0, 1_000).iter().map(|(o, _)| *o).collect();
    assert_eq!(offsets, [7, 8, 9, 11, 12, 13, 14, 15]);
    // The first segment is empty now, and a reader at 0 starts at 7.
    assert_eq!(log.read(0, 1).unwrap()[0].base_offset(), 7);
    assert_eq!(
        fs::metadata(dir.path().join(log_path("cards-0", 0)))
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn an_empty_old_segment_is_always_past_retention_by_age() {
    let dir = TempDir::new("empty");
    let mut log = Log::open(dir.disk(), "e-0", config(130)).unwrap();
    for t in [100, 200, 300] {
        let batch: Vec<Record> = (0..4)
            .map(|i| Record::new(t, format!("k{i}"), "v"))
            .collect();
        log.append(&batch).unwrap();
    }
    log.compact(300, DAY).unwrap();
    assert_eq!(
        fs::metadata(dir.path().join(log_path("e-0", 0)))
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        log.delete_old(0, Some(i64::MAX), None).unwrap(),
        [0],
        "an empty segment has no newest record to keep it"
    );
    assert_eq!(log.start_offset(), 4);
}
