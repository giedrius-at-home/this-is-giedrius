//! The trainer's contract ([`crate::Trainer`]), for a trainer that counts
//! check-ins of kind `in` by station and hour of the week, as
//! [`crate::Average`] does. Each function panics, with a message saying
//! what was expected, where the trainer breaks a clause.

use std::collections::{BTreeMap, BTreeSet};

use crate::record::{CheckIn, Key, Kind};
use crate::train::{Partial, Trainer};
use crate::week::hour_of_week;

/// 2026-12-07T00:00:00Z, a Monday: 01:00 in Amsterdam, hour 1.
const MONDAY: i64 = 1_796_688_000;

fn rows() -> Vec<CheckIn> {
    let mut out = Vec::new();
    let mut x: u64 = 7;
    for trip in 0..600u64 {
        // A small generator, so that the rows are the same on every run.
        x = x
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        out.push(CheckIn {
            trip_id: trip,
            card_id: None,
            station_id: ((x >> 33) % 7) as u16 * 50,
            event_time: MONDAY + ((x >> 20) % (7 * 86_400)) as i64,
            kind: if (x >> 13).is_multiple_of(4) {
                Kind::Out
            } else {
                Kind::In
            },
        });
    }
    out
}

fn files(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
}

fn counted(rows: &[CheckIn]) -> BTreeMap<Key, u64> {
    let mut out = BTreeMap::new();
    for r in rows.iter().filter(|r| r.kind == Kind::In) {
        *out.entry((r.station_id, hour_of_week(r.event_time)))
            .or_insert(0) += 1;
    }
    out
}

pub fn a_part_names_its_files<R: Trainer + ?Sized>(trainer: &mut R) {
    let part = trainer
        .fit_part(&files(&["b", "a", "c"]), &rows()[..10])
        .expect("a part");
    let want: BTreeSet<String> = ["a", "b", "c"].iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(part.files, want, "the part names exactly its files");
    let none = trainer
        .fit_part(&files(&["d"]), &[])
        .expect("a part of no rows");
    assert!(none.checkins.is_empty(), "no rows count nothing");
}

pub fn a_part_counts_check_ins_by_station_and_hour<R: Trainer + ?Sized>(trainer: &mut R) {
    let rows = rows();
    let part = trainer.fit_part(&files(&["f"]), &rows).expect("a part");
    assert_eq!(
        part.checkins,
        counted(&rows),
        "check-ins of kind in, by (station, hour of the week)"
    );
    let total: u64 = part.checkins.values().sum();
    let ins = rows.iter().filter(|r| r.kind == Kind::In).count() as u64;
    assert_eq!(total, ins, "every check-in of kind in once, and no out");
}

pub fn parts_add_up_to_the_whole<R: Trainer + ?Sized>(trainer: &mut R) {
    let rows = rows();
    let whole = trainer
        .fit_part(&files(&["all"]), &rows)
        .expect("the whole");
    for parts in [2, 3, 7, 600] {
        let mut sum: BTreeMap<Key, u64> = BTreeMap::new();
        let size = rows.len().div_ceil(parts);
        for (i, chunk) in rows.chunks(size).enumerate() {
            let p: Partial = trainer
                .fit_part(&[format!("part-{i}")], chunk)
                .expect("a part");
            for (k, n) in p.checkins {
                *sum.entry(k).or_insert(0) += n;
            }
        }
        assert_eq!(sum, whole.checkins, "{parts} parts add up to the whole");
    }
    let mut reversed = rows.clone();
    reversed.reverse();
    let back = trainer.fit_part(&files(&["all"]), &reversed).unwrap();
    assert_eq!(
        back.checkins, whole.checkins,
        "the order of the rows does not matter"
    );
}

pub fn a_part_fitted_again_is_the_same<R: Trainer + ?Sized>(trainer: &mut R) {
    let rows = rows();
    let once = trainer.fit_part(&files(&["x", "y"]), &rows).unwrap();
    let again = trainer.fit_part(&files(&["x", "y"]), &rows).unwrap();
    assert_eq!(once, again, "a retry gives the same partial");
}
