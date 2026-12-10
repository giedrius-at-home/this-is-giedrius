//! What the milestones' tests share: check-ins that are the same on every
//! run, a gate that sends some of them twice and some broken, and ways to
//! read a table back. Every test file uses some of this and none uses all
//! of it.
#![allow(dead_code)]

use std::collections::BTreeMap;

use platform::{CheckIn, EventLog, Kind, Table, TimeRange, partition_for, produce, utc};

/// A small generator (SplitMix64), so that every test sees the same data.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A whole number below `n`.
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Monday 2026-11-02 00:00 UTC, where the drills' data begins.
pub fn start() -> i64 {
    utc(2026, 11, 2, 0, 0)
}

/// The busy stations of the made-up network: the rest stay quiet.
pub const BUSY: [u16; 10] = [3, 41, 112, 150, 207, 233, 280, 312, 366, 399];

/// Check-ins from `from` for `hours` hours, in event-time order, trip ids
/// from `first_trip`. Each busy station has a level of its own for each
/// hour of the day (a morning and an evening peak), and each hour's count
/// is drawn around that level, so that an average over weeks forecasts
/// better than last week alone. About seven in ten are of kind `in`.
pub fn checkins(seed: u64, from: i64, hours: i64, first_trip: u64) -> Vec<CheckIn> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::new();
    let mut trip = first_trip;
    for h in 0..hours {
        let t = from + h * 3600;
        let hour_of_day = (t.rem_euclid(86_400) / 3600) as u64;
        let peak = match hour_of_day {
            6..=8 | 15..=17 => 3,
            9..=14 => 2,
            19..=23 | 0..=4 => 0,
            _ => 1,
        };
        for (i, station) in BUSY.iter().enumerate() {
            let level = peak + (i as u64 % 3);
            // A count between 0 and 2 × level, its mean the level.
            let n = (0..2 * level).filter(|_| rng.below(2) == 0).count() as u64;
            for _ in 0..n {
                out.push(CheckIn {
                    trip_id: trip,
                    card_id: if rng.below(50) == 0 {
                        None
                    } else {
                        Some(rng.below(100_000))
                    },
                    station_id: *station,
                    event_time: t + rng.below(3600) as i64,
                    kind: if rng.below(10) < 7 {
                        Kind::In
                    } else {
                        Kind::Out
                    },
                });
                trip += 1;
            }
        }
    }
    out.sort_by_key(|c| (c.event_time, c.trip_id));
    out
}

/// What the gates send for `events`: each check-in once; every `dup_every`
/// th one sent again at once, as a gate that restarted would; and after
/// every `bad_every` th one, a broken record (0 for none). Returns the
/// broken records' number.
pub fn send<L: EventLog + ?Sized>(
    log: &mut L,
    events: &[CheckIn],
    dup_every: usize,
    bad_every: usize,
) -> usize {
    let mut bad = 0;
    for (i, event) in events.iter().enumerate() {
        produce(log, event).expect("the log takes the check-in");
        if dup_every > 0 && i % dup_every == dup_every - 1 {
            produce(log, event).expect("the log takes it again");
        }
        if bad_every > 0 && i % bad_every == bad_every - 1 {
            let p = partition_for(event.station_id, log.partitions());
            let broken: &[u8] = match bad % 3 {
                0 => b"17,,112,not-a-time,in",
                1 => b"18,5,400,1796688000,in",
                _ => b"19,5,112,1796688000,in,extra",
            };
            log.append(p, broken).expect("the log takes anything");
            bad += 1;
        }
    }
    bad
}

/// Every row of the table's newest version.
pub fn table_rows<T: Table + ?Sized>(table: &T) -> Vec<CheckIn> {
    let snapshot = table
        .snapshot(table.latest().expect("latest"))
        .expect("snapshot");
    let mut rows = Vec::new();
    for file in &snapshot.files {
        rows.extend(table.scan(&snapshot, file, TimeRange::ALL).expect("scan"));
    }
    rows
}

/// Each key with the number of times it is in `rows`.
pub fn key_counts(rows: &[CheckIn]) -> BTreeMap<(u64, Kind), usize> {
    let mut out = BTreeMap::new();
    for r in rows {
        *out.entry(r.key()).or_insert(0) += 1;
    }
    out
}

/// No check-in lost or doubled: the table holds exactly `events`, each
/// once, and nothing else.
pub fn assert_each_once<T: Table + ?Sized>(table: &T, events: &[CheckIn], what: &str) {
    let mut rows = table_rows(table);
    let counts = key_counts(&rows);
    if let Some((key, n)) = counts.iter().find(|(_, n)| **n > 1) {
        panic!("{what}: the check-in {key:?} is in the table {n} times");
    }
    let mut want = events.to_vec();
    rows.sort();
    want.sort();
    let missing = want
        .iter()
        .filter(|e| !counts.contains_key(&e.key()))
        .count();
    assert_eq!(missing, 0, "{what}: {missing} check-ins were lost");
    assert_eq!(
        rows, want,
        "{what}: the table holds other rows than were sent"
    );
}
