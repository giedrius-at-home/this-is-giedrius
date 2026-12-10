//! Milestone 5: consumer groups.
//!
//! Run with `cargo test --test m5_groups`.
//!
//! A group divides a topic's partitions among its members by the range
//! assignor, gives each its records from its position, and keeps the
//! committed offsets in a log of its own, in the layout of
//! `src/group.rs`, which the tests read back themselves. Then a member is
//! stopped between processing and committing, and the tests count what
//! the member that takes over processes again.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use common::{TempDir, close, keyed, read_all};
use stream_log::{
    Error, Group, LogConfig, Message, OffsetReset, Record, Storage, Topic, TopicConfig,
    assign_range,
};

fn topic(storage: Arc<dyn Storage>, partitions: u32) -> Topic {
    Topic::open(
        storage,
        "checkins",
        TopicConfig {
            partitions,
            log: LogConfig {
                segment_bytes: 2_000,
                ..LogConfig::default()
            },
            ..TopicConfig::default()
        },
    )
    .unwrap()
}

/// Sends `n` records of 40 keys, and answers each partition's records in
/// offset order.
fn produce(topic: &mut Topic, n: usize, seed: u64) -> BTreeMap<u32, Vec<(u64, Record)>> {
    let records = keyed(n, 40, 0, seed);
    for chunk in records.chunks(25) {
        topic.send(chunk.to_vec()).unwrap();
    }
    (0..topic.partitions())
        .map(|p| (p, read_all(topic.log(p), 0, 1 << 20)))
        .collect()
}

fn ids(messages: &[Message]) -> Vec<(u32, u64)> {
    messages.iter().map(|m| (m.partition, m.offset)).collect()
}

#[test]
fn the_range_assignor_gives_runs_and_the_first_members_one_more() {
    assert_eq!(assign_range(3, 7), [vec![0, 1, 2], vec![3, 4], vec![5, 6]]);
    assert_eq!(assign_range(1, 4), [vec![0, 1, 2, 3]]);
    assert_eq!(assign_range(2, 6), [vec![0, 1, 2], vec![3, 4, 5]]);
    assert_eq!(
        assign_range(4, 6),
        [vec![0, 1], vec![2, 3], vec![4], vec![5]]
    );
    assert_eq!(
        assign_range(8, 6),
        [
            vec![0],
            vec![1],
            vec![2],
            vec![3],
            vec![4],
            vec![5],
            vec![],
            vec![]
        ]
    );
    assert_eq!(assign_range(0, 6), Vec::<Vec<u32>>::new());
    for members in 1..10 {
        for partitions in 0..20 {
            let all: Vec<u32> = assign_range(members, partitions).concat();
            assert_eq!(all, (0..partitions).collect::<Vec<u32>>());
        }
    }
}

#[test]
fn every_join_and_leave_is_a_rebalance_by_name() {
    let dir = TempDir::new("members");
    let mut group = Group::open(dir.disk(), "g", "checkins", 5, OffsetReset::Earliest).unwrap();
    assert_eq!(group.generation(), 0);
    assert_eq!(group.members(), Vec::<String>::new());
    assert_eq!(group.join("zoe").unwrap(), 1);
    assert_eq!(group.assignment("zoe"), [0, 1, 2, 3, 4]);
    assert_eq!(group.join("adam").unwrap(), 2);
    assert_eq!(group.members(), ["adam", "zoe"]);
    assert_eq!(
        group.assignment("adam"),
        [0, 1, 2],
        "members in order of name"
    );
    assert_eq!(group.assignment("zoe"), [3, 4]);
    assert_eq!(group.assignment("nobody"), Vec::<u32>::new());
    assert!(matches!(group.join("adam"), Err(Error::MemberExists(m)) if m == "adam"));
    assert!(matches!(group.leave("nobody"), Err(Error::UnknownMember(m)) if m == "nobody"));
    assert_eq!(
        group.generation(),
        2,
        "a refused join or leave changes nothing"
    );
    assert_eq!(group.join("mia").unwrap(), 3);
    assert_eq!(group.assignment("mia"), [2, 3]);
    assert_eq!(group.leave("adam").unwrap(), 4);
    assert_eq!(group.assignment("mia"), [0, 1, 2]);
    assert_eq!(group.assignment("zoe"), [3, 4]);
}

#[test]
fn a_poll_reads_each_partition_from_its_position_in_turn() {
    let dir = TempDir::new("poll");
    let mut topic = topic(dir.disk(), 3);
    let data = produce(&mut topic, 120, 1);
    let mut group = Group::open(dir.disk(), "g", "checkins", 3, OffsetReset::Earliest).unwrap();
    let generation = group.join("a").unwrap();
    let mut seen: BTreeMap<u32, Vec<(u64, Record)>> = BTreeMap::new();
    loop {
        let messages = group.poll(&topic, "a", generation, 7).unwrap();
        if messages.is_empty() {
            break;
        }
        // Partition by partition, each in offset order, at most 7 each.
        let mut last = None;
        let mut per = BTreeMap::new();
        for m in &messages {
            assert!(
                last <= Some((m.partition, m.offset)),
                "{:?}",
                ids(&messages)
            );
            last = Some((m.partition, m.offset));
            *per.entry(m.partition).or_insert(0) += 1;
            seen.entry(m.partition)
                .or_default()
                .push((m.offset, m.record.clone()));
        }
        assert!(per.values().all(|&n| n <= 7));
        for p in 0..3 {
            if let Some(&(offset, _)) = seen.get(&p).and_then(|s| s.last()) {
                assert_eq!(group.position(p), Some(offset + 1));
            }
        }
    }
    for p in 0..3 {
        assert_eq!(
            seen.get(&p).cloned().unwrap_or_default(),
            data[&p],
            "partition {p}"
        );
    }
    assert_eq!(
        group.poll(&topic, "a", generation, 0).unwrap(),
        Vec::<Message>::new()
    );
}

#[test]
fn a_commit_appends_the_positions_to_the_offsets_log() {
    let dir = TempDir::new("commit");
    let mut topic = topic(dir.disk(), 4);
    produce(&mut topic, 100, 2);
    {
        let mut group =
            Group::open(dir.disk(), "journeys", "checkins", 4, OffsetReset::Earliest).unwrap();
        let generation = group.join("a").unwrap();
        group.join("b").unwrap();
        let generation_b = group.generation();
        assert!(matches!(
            group.poll(&topic, "a", generation, 5),
            Err(Error::StaleGeneration { given, current }) if (given, current) == (generation, generation_b)
        ));
        // a has 0 and 1, b has 2 and 3; b polls only.
        group.poll(&topic, "a", generation_b, 5).unwrap();
        group.poll(&topic, "a", generation_b, 3).unwrap();
        group.commit("a", generation_b).unwrap();
        group.commit("b", generation_b).unwrap();
        assert_eq!(group.committed(0), Some(8));
        assert_eq!(group.committed(1), Some(8));
        assert_eq!(
            group.committed(2),
            None,
            "b had no position, and committed nothing"
        );
        group.poll(&topic, "b", generation_b, 2).unwrap();
        group.commit("b", generation_b).unwrap();
    }
    // The offsets log, read as a log: one batch for each commit that had
    // positions, a record for each partition in order.
    let offsets =
        stream_log::Log::open(dir.disk(), "__consumer_offsets", LogConfig::default()).unwrap();
    let batches = offsets.read(0, u64::MAX).unwrap();
    let records: Vec<Vec<Record>> = batches
        .iter()
        .map(|b| b.records.iter().map(|(_, r)| r.clone()).collect())
        .collect();
    let commit = |p: u32, offset: u64| {
        Record::new(0, format!("journeys/checkins/{p}"), offset.to_be_bytes())
    };
    assert_eq!(
        records,
        [
            vec![commit(0, 8), commit(1, 8)],
            vec![commit(2, 2), commit(3, 2)]
        ],
        "the offsets log"
    );
    close(offsets);
    // Opened again, the group knows its offsets, and starts there.
    let mut group =
        Group::open(dir.disk(), "journeys", "checkins", 4, OffsetReset::Earliest).unwrap();
    assert_eq!(
        (0..4).map(|p| group.committed(p)).collect::<Vec<_>>(),
        [Some(8), Some(8), Some(2), Some(2)]
    );
    let generation = group.join("c").unwrap();
    let messages = group.poll(&topic, "c", generation, 1).unwrap();
    assert_eq!(ids(&messages), [(0, 8), (1, 8), (2, 2), (3, 2)]);
}

#[test]
fn a_rebalance_forgets_positions_and_refuses_the_old_generation() {
    let dir = TempDir::new("stale");
    let mut topic = topic(dir.disk(), 2);
    produce(&mut topic, 60, 3);
    let mut group = Group::open(dir.disk(), "g", "checkins", 2, OffsetReset::Earliest).unwrap();
    let first = group.join("a").unwrap();
    group.poll(&topic, "a", first, 4).unwrap();
    group.commit("a", first).unwrap();
    group.poll(&topic, "a", first, 3).unwrap();
    assert_eq!(group.position(0), Some(7));
    let second = group.join("b").unwrap();
    assert_eq!((group.position(0), group.position(1)), (None, None));
    match group.commit("a", first) {
        Err(Error::StaleGeneration { given, current }) => {
            assert_eq!((given, current), (first, second))
        }
        other => panic!("a commit of an old generation: {other:?}"),
    }
    assert_eq!(
        group.committed(0),
        Some(4),
        "the refused commit changed nothing"
    );
    assert!(matches!(
        group.poll(&topic, "x", second, 1),
        Err(Error::UnknownMember(_))
    ));
    // The new owner of partition 1 starts from the last commit.
    let messages = group.poll(&topic, "b", second, 100).unwrap();
    assert_eq!(messages[0].offset, 4);
    assert_eq!(messages[0].partition, 1);
}

#[test]
fn a_member_stopped_between_processing_and_committing_costs_repeats_not_losses() {
    let dir = TempDir::new("at-least-once");
    let mut topic = topic(dir.disk(), 3);
    let data = produce(&mut topic, 150, 4);
    let mut group = Group::open(dir.disk(), "g", "checkins", 3, OffsetReset::Earliest).unwrap();
    let mut processed: Vec<(u32, u64)> = Vec::new();
    let generation = group.join("a").unwrap();
    // a processes and commits three rounds, then processes a fourth and
    // stops before its commit.
    let mut committed_upto = 0;
    for round in 0..4 {
        let messages = group.poll(&topic, "a", generation, 5).unwrap();
        processed.extend(ids(&messages));
        if round < 3 {
            group.commit("a", generation).unwrap();
            committed_upto = processed.len();
        }
    }
    let repeated: Vec<(u32, u64)> = processed[committed_upto..].to_vec();
    assert_eq!(repeated.len(), 15);
    group.leave("a").unwrap();
    // b takes everything over and reads to the end.
    let generation = group.join("b").unwrap();
    let mut by_b = Vec::new();
    loop {
        let messages = group.poll(&topic, "b", generation, 10).unwrap();
        if messages.is_empty() {
            break;
        }
        by_b.extend(ids(&messages));
        group.commit("b", generation).unwrap();
    }
    // Nothing is lost, and what is seen twice is exactly a's last round.
    let mut all: Vec<(u32, u64)> = processed.iter().chain(&by_b).copied().collect();
    all.sort();
    let mut twice: Vec<(u32, u64)> = all
        .windows(2)
        .filter(|w| w[0] == w[1])
        .map(|w| w[0])
        .collect();
    all.dedup();
    let every: Vec<(u32, u64)> = data
        .iter()
        .flat_map(|(p, records)| records.iter().map(move |(o, _)| (*p, *o)))
        .collect();
    assert_eq!(all, every, "every record processed at least once");
    let mut want = repeated.clone();
    want.sort();
    twice.sort();
    assert_eq!(
        twice, want,
        "the records processed twice: those of the commit that never came"
    );
}

#[test]
fn with_no_committed_offset_the_reset_decides() {
    let dir = TempDir::new("reset");
    let mut topic = topic(dir.disk(), 2);
    let data = produce(&mut topic, 40, 5);
    let mut earliest = Group::open(dir.disk(), "e", "checkins", 2, OffsetReset::Earliest).unwrap();
    let g = earliest.join("m").unwrap();
    let got = earliest.poll(&topic, "m", g, 1).unwrap();
    assert_eq!(ids(&got), [(0, 0), (1, 0)]);
    close(earliest);

    let mut latest = Group::open(dir.disk(), "l", "checkins", 2, OffsetReset::Latest).unwrap();
    let g = latest.join("m").unwrap();
    assert_eq!(
        latest.poll(&topic, "m", g, 100).unwrap(),
        Vec::<Message>::new()
    );
    let ends: Vec<u64> = data.values().map(|r| r.len() as u64).collect();
    assert_eq!(latest.position(0), Some(ends[0]));
    topic
        .send(vec![Record::keyless(1, "new"), Record::keyless(2, "newer")])
        .unwrap();
    let got = latest.poll(&topic, "m", g, 100).unwrap();
    assert_eq!(
        ids(&got),
        [(0, ends[0]), (1, ends[1])],
        "only what came after"
    );
    close(latest);

    let mut none = Group::open(dir.disk(), "n", "checkins", 2, OffsetReset::None).unwrap();
    let g = none.join("m").unwrap();
    assert!(matches!(
        none.poll(&topic, "m", g, 1),
        Err(Error::NoOffset { partition: 0 })
    ));
}

#[test]
fn a_committed_offset_that_retention_deleted_is_reset() {
    let dir = TempDir::new("deleted");
    let mut topic = topic(dir.disk(), 1);
    produce(&mut topic, 200, 6);
    for reset in [
        OffsetReset::Earliest,
        OffsetReset::Latest,
        OffsetReset::None,
    ] {
        let mut group = Group::open(dir.disk(), "g", "checkins", 1, reset).unwrap();
        if group.committed(0).is_none() {
            let g = group.join("m").unwrap();
            group.poll(&topic, "m", g, 3).unwrap();
            group.commit("m", g).unwrap();
            group.leave("m").unwrap();
        }
        assert_eq!(group.committed(0), Some(3));
        close(group);
    }
    let deleted = topic.log_mut(0).delete_old(0, None, Some(1)).unwrap();
    assert!(!deleted.is_empty());
    let (start, end) = (topic.log(0).start_offset(), topic.log(0).next_offset());
    assert!(start > 3);
    for (reset, want) in [
        (OffsetReset::Earliest, Ok(start)),
        (OffsetReset::Latest, Ok(end)),
        (OffsetReset::None, Err(())),
    ] {
        let mut group = Group::open(dir.disk(), "g", "checkins", 1, reset).unwrap();
        let g = group.join("m").unwrap();
        match (group.poll(&topic, "m", g, 0), want) {
            (Ok(_), Ok(position)) => assert_eq!(group.position(0), Some(position), "{reset:?}"),
            (
                Err(Error::OffsetOutOfRange {
                    offset,
                    start: s,
                    end: e,
                }),
                Err(()),
            ) => {
                assert_eq!((offset, s, e), (3, start, end));
            }
            (got, _) => panic!("{reset:?} with a deleted committed offset: {got:?}"),
        }
    }
}

#[test]
fn groups_and_topics_share_the_offsets_log_without_mixing() {
    let dir = TempDir::new("share");
    let mut topic = topic(dir.disk(), 2);
    produce(&mut topic, 50, 7);
    for (name, n) in [("alerts", 2), ("counts", 5), ("alerts", 4)] {
        let mut group =
            Group::open(dir.disk(), name, "checkins", 2, OffsetReset::Earliest).unwrap();
        let g = group.join("m").unwrap();
        group.poll(&topic, "m", g, n).unwrap();
        group.commit("m", g).unwrap();
    }
    // Another topic's offsets in the same log.
    {
        let mut other =
            Group::open(dir.disk(), "alerts", "trips", 2, OffsetReset::Earliest).unwrap();
        let mut trips = Topic::open(
            dir.disk(),
            "trips",
            TopicConfig {
                partitions: 2,
                ..TopicConfig::default()
            },
        )
        .unwrap();
        trips.send(vec![Record::keyless(0, "x"); 4]).unwrap();
        let g = other.join("m").unwrap();
        other.poll(&trips, "m", g, 1).unwrap();
        other.commit("m", g).unwrap();
    }
    let alerts = Group::open(dir.disk(), "alerts", "checkins", 2, OffsetReset::Earliest).unwrap();
    assert_eq!(
        (alerts.committed(0), alerts.committed(1)),
        (Some(6), Some(6))
    );
    close(alerts);
    let counts = Group::open(dir.disk(), "counts", "checkins", 2, OffsetReset::Earliest).unwrap();
    assert_eq!(
        (counts.committed(0), counts.committed(1)),
        (Some(5), Some(5))
    );
}

#[test]
fn an_offset_that_is_not_eight_bytes_is_corrupt() {
    let dir = TempDir::new("bad-offset");
    {
        let mut log =
            stream_log::Log::open(dir.disk(), "__consumer_offsets", LogConfig::default()).unwrap();
        log.append(&[Record::new(0, "g/checkins/0", vec![0; 4])])
            .unwrap();
    }
    assert!(matches!(
        Group::open(dir.disk(), "g", "checkins", 1, OffsetReset::Earliest),
        Err(Error::Corrupt { .. })
    ));
    // Another group's record is none of this group's business.
    assert!(Group::open(dir.disk(), "h", "checkins", 1, OffsetReset::Earliest).is_ok());
}
