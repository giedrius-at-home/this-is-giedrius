//! Milestone 6: tumbling windows in event time, with a watermark.
//!
//! Run with `cargo test --test m6_windows`.
//!
//! First a hand-worked example, record by record, with the watermark and
//! the results written out; then the rules one at a time; then
//! thousands of check-ins that arrive out of order, set beside the model
//! in `tests/common/mod.rs`. Last, the count runs over a group member,
//! and a member that stops shows what at least once does to a count.

mod common;

use common::{Model, TempDir, checkins, close};
use stream_log::{
    Group, OffsetReset, Record, Topic, TopicConfig, WindowResult, Windows, run_windows, window_of,
};

const MIN: i64 = 60_000;
/// 08:00 on the day of the example, in milliseconds.
const EIGHT: i64 = 1_796_626_800_000;

fn at(minutes: i64, seconds: i64) -> i64 {
    EIGHT + minutes * MIN + seconds * 1_000
}

fn checkin(t: i64) -> Record {
    Record::new(t, "Utrecht Centraal", "card")
}

fn result(key: &str, start: i64, size: i64, count: u64) -> WindowResult {
    WindowResult {
        start,
        end: start + size,
        key: key.as_bytes().to_vec(),
        count,
    }
}

#[test]
fn a_time_falls_in_the_window_that_starts_at_or_before_it() {
    assert_eq!(window_of(0, 300_000), (0, 300_000));
    assert_eq!(window_of(299_999, 300_000), (0, 300_000));
    assert_eq!(window_of(300_000, 300_000), (300_000, 600_000));
    assert_eq!(window_of(at(4, 59), 5 * MIN), (at(0, 0), at(5, 0)));
    assert_eq!(
        window_of(-1, 300_000),
        (-300_000, 0),
        "before 1970, rounded down"
    );
    assert_eq!(window_of(-300_000, 300_000), (-300_000, 0));
    assert_eq!(window_of(7, 1), (7, 8));
}

#[test]
fn the_hand_worked_example() {
    // Windows of five minutes, an allowance of ten, one partition.
    let mut w = Windows::new(5 * MIN, 10 * MIN, &[0]);
    let u = "Utrecht Centraal";
    assert_eq!(w.watermark(), None);
    let steps: [(i64, Option<i64>, Vec<WindowResult>, u64); 8] = [
        // 08:01:00 counts in 08:00 to 08:05; the watermark is 07:51.
        (at(1, 0), Some(at(-9, 0)), vec![], 0),
        // 08:12:00 moves it to 08:02.
        (at(12, 0), Some(at(2, 0)), vec![], 0),
        // 08:04:00 is behind the watermark, and its window is open: counted.
        (at(4, 0), Some(at(2, 0)), vec![], 0),
        // 08:16:00 moves it to 08:06: 08:00 to 08:05 closes with 2.
        (
            at(16, 0),
            Some(at(6, 0)),
            vec![result(u, at(0, 0), 5 * MIN, 2)],
            0,
        ),
        // 08:03:00: its window has closed. Late, dropped.
        (at(3, 0), Some(at(6, 0)), vec![], 1),
        // 08:09:50: behind the watermark too, but 08:05 to 08:10 is open.
        (at(9, 50), Some(at(6, 0)), vec![], 1),
        // 08:21:00 moves it to 08:11: 08:05 to 08:10 closes with 1.
        (
            at(21, 0),
            Some(at(11, 0)),
            vec![result(u, at(5, 0), 5 * MIN, 1)],
            1,
        ),
        // 08:09:59 is a second later than one that counted, and late now.
        (at(9, 59), Some(at(11, 0)), vec![], 2),
    ];
    for (i, (t, watermark, closed, late)) in steps.into_iter().enumerate() {
        assert_eq!(w.process(0, &checkin(t)), closed, "check-in {i}");
        assert_eq!(w.watermark(), watermark, "the watermark after check-in {i}");
        assert_eq!(w.late(), late, "the late check-ins after check-in {i}");
    }
    // Still open: 08:10 to 08:15 (08:12) and 08:15 to 08:20 (08:16), and
    // 08:20 to 08:25 (08:21).
    assert_eq!(w.open_windows(), 3);
}

#[test]
fn the_watermark_is_the_minimum_over_partitions_once_all_have_spoken() {
    let mut w = Windows::new(MIN, 0, &[0, 3, 7]);
    assert!(w.process(0, &checkin(at(10, 0))).is_empty());
    assert!(w.process(7, &checkin(at(20, 0))).is_empty());
    assert_eq!(w.watermark(), None, "partition 3 has said nothing");
    assert!(
        w.process(0, &checkin(at(30, 0))).is_empty(),
        "nothing closes yet"
    );
    assert_eq!(w.open_windows(), 3);
    let closed = w.process(3, &checkin(at(15, 30)));
    assert_eq!(
        w.watermark(),
        Some(at(15, 30)),
        "the smallest of 30:00, 15:30 and 20:00"
    );
    assert_eq!(
        closed,
        [result("Utrecht Centraal", at(10, 0), MIN, 1)],
        "08:10 closes; 08:15 holds 15:30 and stays open"
    );
    // The slow partition moves, and the minimum with it.
    let closed = w.process(3, &checkin(at(25, 0)));
    assert_eq!(
        w.watermark(),
        Some(at(20, 0)),
        "now partition 7 is the slowest"
    );
    assert_eq!(
        closed,
        [result("Utrecht Centraal", at(15, 0), MIN, 1)],
        "08:15 closes; 08:20 to 08:21 ends after the watermark and stays open"
    );
}

#[test]
fn windows_close_in_order_of_start_and_then_of_key() {
    let mut w = Windows::new(MIN, 0, &[0, 1]);
    for (p, t, key) in [
        (0, at(1, 10), "b"),
        (0, at(0, 5), "c"),
        (0, at(1, 20), "a"),
        (0, at(0, 50), "a"),
        (0, at(0, 55), "c"),
        (0, at(2, 30), "d"),
        (1, at(3, 0), "z"),
    ] {
        let mut record = checkin(t);
        record.key = Some(key.as_bytes().to_vec());
        let closed = w.process(p, &record);
        if p == 1 {
            assert_eq!(
                closed,
                [
                    result("a", at(0, 0), MIN, 1),
                    result("c", at(0, 0), MIN, 2),
                    result("a", at(1, 0), MIN, 1),
                    result("b", at(1, 0), MIN, 1),
                ]
            );
        } else {
            assert!(closed.is_empty());
        }
    }
    assert_eq!(w.watermark(), Some(at(2, 30)));
    assert_eq!(w.open_windows(), 2, "d at 08:02 and z at 08:03");
}

#[test]
fn a_record_without_a_key_counts_under_the_empty_key() {
    let mut w = Windows::new(MIN, 0, &[0]);
    w.process(0, &Record::keyless(at(0, 1), "x"));
    w.process(0, &Record::keyless(at(0, 2), "y"));
    let closed = w.process(0, &Record::keyless(at(1, 0), "z"));
    assert_eq!(closed, [result("", at(0, 0), MIN, 2)]);
}

#[test]
fn a_late_record_changes_nothing_but_the_late_count() {
    let mut w = Windows::new(MIN, 0, &[0, 1]);
    w.process(0, &checkin(at(5, 0)));
    w.process(1, &checkin(at(5, 0)));
    let open = w.open_windows();
    assert!(w.process(1, &checkin(at(1, 0))).is_empty());
    assert_eq!(
        (w.late(), w.open_windows(), w.watermark()),
        (1, open, Some(at(5, 0)))
    );
}

#[test]
fn a_partition_that_is_not_an_input_is_refused() {
    let mut w = Windows::new(MIN, 0, &[0, 1]);
    assert!(w.process(1, &checkin(at(0, 0))).is_empty());
    let refused = std::panic::catch_unwind(move || w.process(2, &checkin(at(0, 0))));
    assert!(refused.is_err(), "a record of partition 2 must panic");
}

#[test]
fn thousands_of_late_check_ins_count_as_the_model_counts() {
    for (size, allowance, partitions, seed) in [
        (5 * MIN, 0, 1, 1),
        (5 * MIN, MIN, 3, 2),
        (MIN, 10 * MIN, 4, 3),
        (5 * MIN, 2 * MIN, 2, 4),
        (15 * MIN, 30_000, 3, 5),
    ] {
        let parts: Vec<u32> = (0..partitions).collect();
        let mut w = Windows::new(size, allowance, &parts);
        let mut model = Model::new(size, allowance, &parts);
        for (i, (p, record)) in checkins(3_000, 30, partitions, seed)
            .into_iter()
            .enumerate()
        {
            let want = model.process(p, &record);
            assert_eq!(
                w.process(p, &record),
                want,
                "windows of {size} ms, allowance {allowance} ms: check-in {i}"
            );
            assert_eq!(
                w.watermark(),
                model.watermark(),
                "the watermark after check-in {i}"
            );
        }
        assert_eq!(w.late(), model.late);
        assert!(
            model.late > 0 || allowance > 0,
            "the data has late check-ins"
        );
        assert_eq!(w.open_windows(), model.open_windows());
    }
}

#[test]
fn a_larger_allowance_holds_more_state_and_drops_fewer() {
    let data = checkins(3_000, 40, 2, 9);
    let run = |allowance| {
        let mut w = Windows::new(MIN, allowance, &[0, 1]);
        let mut most = 0;
        for (p, record) in &data {
            w.process(*p, record);
            most = most.max(w.open_windows());
        }
        (most, w.late())
    };
    let (small_state, small_late) = run(0);
    let (big_state, big_late) = run(15 * MIN);
    assert!(big_state > small_state && big_late < small_late);
    assert_eq!(big_late, 0, "no check-in is more than 12 minutes late");
}

fn topic_of(dir: &TempDir, partitions: u32, data: &[(u32, Record)]) -> Topic {
    let mut topic = Topic::open(
        dir.disk(),
        "checkins",
        TopicConfig {
            partitions,
            ..TopicConfig::default()
        },
    )
    .unwrap();
    for chunk in data.chunks(50) {
        topic
            .send(chunk.iter().map(|(_, r)| r.clone()).collect())
            .unwrap();
    }
    topic
}

#[test]
fn run_windows_counts_what_a_member_polls_and_commits_after() {
    let dir = TempDir::new("member");
    let data = checkins(1_500, 20, 3, 6);
    let topic = topic_of(&dir, 3, &data);
    let mut group =
        Group::open(dir.disk(), "counts", "checkins", 3, OffsetReset::Earliest).unwrap();
    let a = group.join("a").unwrap();
    group.join("b").unwrap();
    let generation = group.generation();
    assert_eq!(a + 1, generation);
    for member in ["a", "b"] {
        let parts = group.assignment(member);
        let mut w = Windows::new(5 * MIN, MIN, &parts);
        let mut model = Model::new(5 * MIN, MIN, &parts);
        loop {
            let before: Vec<Option<u64>> = parts.iter().map(|&p| group.committed(p)).collect();
            let results = run_windows(&mut group, &topic, member, generation, &mut w, 40).unwrap();
            let after: Vec<Option<u64>> = parts.iter().map(|&p| group.committed(p)).collect();
            if before == after {
                assert!(results.is_empty());
                break;
            }
            // The same records, in the order a poll gives them.
            let mut want = Vec::new();
            for (i, &p) in parts.iter().enumerate() {
                let from = before[i].unwrap_or(0);
                let to = after[i].unwrap();
                let records = common::read_all(topic.log(p), from, 1 << 20);
                for (offset, record) in records {
                    if offset < to {
                        want.extend(model.process(p, &record));
                    }
                }
            }
            assert_eq!(results, want, "member {member}");
        }
        assert_eq!(w.late(), model.late);
        for &p in &parts {
            assert_eq!(
                group.committed(p),
                Some(topic.log(p).next_offset()),
                "committed after processing"
            );
        }
    }
}

#[test]
fn a_member_that_stops_after_its_commit_loses_its_open_windows() {
    let dir = TempDir::new("lost");
    // Four check-ins in 08:00 to 08:05, then one an hour later.
    let mut data: Vec<(u32, Record)> = (0..4).map(|i| (0, checkin(at(1, i)))).collect();
    data.push((0, checkin(at(60, 0))));
    let topic = topic_of(&dir, 1, &data);
    let mut group =
        Group::open(dir.disk(), "counts", "checkins", 1, OffsetReset::Earliest).unwrap();

    // Without a stop the window comes out with all four.
    let g = group.join("whole").unwrap();
    let mut w = Windows::new(5 * MIN, 0, &[0]);
    let mut results = run_windows(&mut group, &topic, "whole", g, &mut w, 4).unwrap();
    results.extend(run_windows(&mut group, &topic, "whole", g, &mut w, 4).unwrap());
    assert_eq!(results, [result("Utrecht Centraal", at(0, 0), 5 * MIN, 4)]);
    group.leave("whole").unwrap();

    // Again in a fresh group: a commits its four records, their count
    // only in its memory, and stops; b starts after them.
    close(group);
    let mut group = Group::open(dir.disk(), "again", "checkins", 1, OffsetReset::Earliest).unwrap();
    let g = group.join("a").unwrap();
    let mut wa = Windows::new(5 * MIN, 0, &[0]);
    assert!(
        run_windows(&mut group, &topic, "a", g, &mut wa, 4)
            .unwrap()
            .is_empty()
    );
    assert_eq!(group.committed(0), Some(4));
    group.leave("a").unwrap();
    let g = group.join("b").unwrap();
    let mut wb = Windows::new(5 * MIN, 0, &[0]);
    assert!(
        run_windows(&mut group, &topic, "b", g, &mut wb, 4)
            .unwrap()
            .is_empty(),
        "the window of 08:00 is gone with a: at least once is not enough for state"
    );
    assert_eq!(wb.open_windows(), 1);
}
