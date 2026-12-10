//! The table's contract ([`crate::Table`]). Each function takes an empty
//! table and panics, with a message saying what was expected, where the
//! table breaks a clause.

use crate::error::Error;
use crate::record::{CheckIn, Kind, TimeRange};
use crate::table::{Batch, Commit, Table};

/// Check-in `trip` at `station`, at `t` seconds.
pub fn row(trip: u64, station: u16, t: i64) -> CheckIn {
    CheckIn {
        trip_id: trip,
        card_id: Some(1000 + trip),
        station_id: station,
        event_time: t,
        kind: if trip.is_multiple_of(2) {
            Kind::In
        } else {
            Kind::Out
        },
    }
}

/// `n` rows from trip `first` on, a minute apart from `t`.
pub fn rows(first: u64, n: u64, t: i64) -> Vec<CheckIn> {
    (0..n)
        .map(|i| row(first + i, (first + i) as u16 % 400, t + 60 * i as i64))
        .collect()
}

pub fn batch(writer: &str, sequence: u64, at_ms: i64, rows: Vec<CheckIn>) -> Batch {
    Batch {
        writer: writer.to_owned(),
        sequence,
        at_ms,
        rows,
    }
}

/// Every row of a version, file by file, in order.
pub fn all_rows<T: Table + ?Sized>(table: &T, version: u64) -> Vec<CheckIn> {
    let snapshot = table.snapshot(version).expect("the snapshot");
    let mut out = Vec::new();
    for file in &snapshot.files {
        out.extend(
            table
                .scan(&snapshot, file, TimeRange::ALL)
                .expect("a scan of a file of the snapshot"),
        );
    }
    out
}

const T0: i64 = 1_796_688_000; // 2026-12-07T00:00:00Z

pub fn an_empty_table_is_version_0<T: Table + ?Sized>(table: &mut T) {
    assert_eq!(table.latest(), Ok(0), "an empty table is at version 0");
    let s = table.snapshot(0).expect("version 0 exists");
    assert_eq!((s.version, s.files.len(), s.rows), (0, 0, 0));
    assert_eq!(table.history(), Ok(Vec::new()), "no history");
    assert_eq!(table.sequence("w"), Ok(None), "no writer has committed");
    assert_eq!(table.version_at(i64::MAX), Ok(0));
}

pub fn a_commit_adds_one_version_and_one_file<T: Table + ?Sized>(table: &mut T) {
    let first = rows(1, 5, T0);
    assert_eq!(
        table.commit(&batch("w", 10, 1000, first.clone())),
        Ok(Commit::New { version: 1 })
    );
    let second = rows(6, 3, T0 + 3600);
    assert_eq!(
        table.commit(&batch("w", 20, 2000, second.clone())),
        Ok(Commit::New { version: 2 })
    );
    assert_eq!(table.latest(), Ok(2));
    let s = table.snapshot(2).unwrap();
    assert_eq!(s.files.len(), 2, "one file a commit");
    assert_eq!((s.rows, s.at_ms), (8, 2000));
    let history = table.history().unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(
        (history[0].version, history[0].sequence, history[0].rows),
        (1, 10, 5)
    );
    assert_eq!(history[0].file.as_ref(), Some(&s.files[0]));
    assert_eq!(history[1].writer, "w");
    assert_eq!(
        table.scan(&s, &s.files[0], TimeRange::ALL).unwrap(),
        first,
        "a file holds exactly its batch's rows, in order"
    );
    assert_eq!(all_rows(table, 2), [first, second].concat());
    assert_eq!(table.sequence("w"), Ok(Some(20)));
}

pub fn a_repeated_commit_adds_nothing<T: Table + ?Sized>(table: &mut T) {
    let b = batch("drukte-writer/checkins/0", 8000, 1000, rows(1, 4, T0));
    assert_eq!(table.commit(&b), Ok(Commit::New { version: 1 }));
    assert_eq!(
        table.commit(&b),
        Ok(Commit::Skipped { have: 8000 }),
        "the same batch again"
    );
    let older = batch("drukte-writer/checkins/0", 7999, 1500, rows(100, 2, T0));
    assert_eq!(
        table.commit(&older),
        Ok(Commit::Skipped { have: 8000 }),
        "a batch whose sequence is below the table's"
    );
    assert_eq!(table.latest(), Ok(1), "skipped commits make no version");
    assert_eq!(all_rows(table, 1).len(), 4, "and add no rows");
    let next = batch("drukte-writer/checkins/0", 8001, 2000, rows(5, 1, T0));
    assert_eq!(table.commit(&next), Ok(Commit::New { version: 2 }));
}

pub fn writers_are_independent<T: Table + ?Sized>(table: &mut T) {
    assert_eq!(
        table.commit(&batch("a", 100, 1, rows(1, 1, T0))),
        Ok(Commit::New { version: 1 })
    );
    assert_eq!(
        table.commit(&batch("b", 5, 2, rows(2, 1, T0))),
        Ok(Commit::New { version: 2 }),
        "writer b's sequence is its own, below a's"
    );
    assert_eq!(table.sequence("a"), Ok(Some(100)));
    assert_eq!(table.sequence("b"), Ok(Some(5)));
    assert_eq!(table.sequence("c"), Ok(None));
    assert_eq!(
        table.commit(&batch("b", 5, 3, rows(3, 1, T0))),
        Ok(Commit::Skipped { have: 5 })
    );
}

pub fn a_commit_of_no_rows_records_progress<T: Table + ?Sized>(table: &mut T) {
    table.commit(&batch("w", 3, 1, rows(1, 2, T0))).unwrap();
    assert_eq!(
        table.commit(&batch("w", 7, 2, Vec::new())),
        Ok(Commit::New { version: 2 }),
        "a batch of no rows is a version"
    );
    let s = table.snapshot(2).unwrap();
    assert_eq!((s.files.len(), s.rows), (1, 2), "and adds no file");
    assert_eq!(table.history().unwrap()[1].file, None);
    assert_eq!(table.sequence("w"), Ok(Some(7)), "but moves the sequence");
    assert_eq!(
        table.commit(&batch("w", 7, 3, rows(9, 1, T0))),
        Ok(Commit::Skipped { have: 7 })
    );
}

pub fn a_snapshot_does_not_move<T: Table + ?Sized>(table: &mut T) {
    table.commit(&batch("w", 1, 10, rows(1, 6, T0))).unwrap();
    table.commit(&batch("v", 1, 20, rows(10, 2, T0))).unwrap();
    let before = table.snapshot(2).unwrap();
    let rows_before = all_rows(table, 2);
    for i in 0..20 {
        table
            .commit(&batch("w", 2 + i, 30 + i as i64, rows(100 + 10 * i, 3, T0)))
            .unwrap();
    }
    assert_eq!(table.latest(), Ok(22));
    assert_eq!(
        table.snapshot(2).unwrap(),
        before,
        "version 2 has not moved"
    );
    assert_eq!(all_rows(table, 2), rows_before, "nor have its rows");
    let range = TimeRange::new(T0 + 60, T0 + 240);
    assert_eq!(
        table.scan(&before, &before.files[0], range).unwrap().len(),
        3
    );
}

pub fn a_scan_keeps_a_half_open_range<T: Table + ?Sized>(table: &mut T) {
    // Rows at T0, T0 + 60, …, T0 + 540.
    table.commit(&batch("w", 1, 1, rows(1, 10, T0))).unwrap();
    let s = table.snapshot(1).unwrap();
    let times = |from: i64, to: i64| -> Vec<i64> {
        table
            .scan(&s, &s.files[0], TimeRange::new(from, to))
            .unwrap()
            .into_iter()
            .map(|r| r.event_time - T0)
            .collect()
    };
    assert_eq!(times(T0 + 60, T0 + 180), [60, 120], "from is in, to is out");
    assert_eq!(times(T0 + 61, T0 + 181), [120, 180]);
    assert_eq!(times(T0, T0), Vec::<i64>::new(), "an empty range");
    assert_eq!(times(T0 + 600, T0 + 9000), Vec::<i64>::new());
    assert_eq!(times(i64::MIN, i64::MAX).len(), 10);
}

pub fn versions_and_files_that_do_not_exist_are_errors<T: Table + ?Sized>(table: &mut T) {
    assert_eq!(table.snapshot(1), Err(Error::NoVersion(1)));
    table.commit(&batch("w", 1, 1, rows(1, 2, T0))).unwrap();
    assert_eq!(table.snapshot(2), Err(Error::NoVersion(2)));
    let v0 = table.snapshot(0).unwrap();
    let v1 = table.snapshot(1).unwrap();
    assert!(
        matches!(
            table.scan(&v0, &v1.files[0], TimeRange::ALL),
            Err(Error::NoFile(_))
        ),
        "a file of version 1 is not in version 0"
    );
    assert!(matches!(
        table.scan(&v1, "no-such-file", TimeRange::ALL),
        Err(Error::NoFile(_))
    ));
}

pub fn a_bad_writer_id_is_refused<T: Table + ?Sized>(table: &mut T) {
    assert!(matches!(
        table.commit(&batch("", 1, 1, rows(1, 1, T0))),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        table.commit(&batch("a\nb", 1, 1, rows(1, 1, T0))),
        Err(Error::Invalid(_))
    ));
    assert_eq!(table.latest(), Ok(0), "a refused commit adds nothing");
}

pub fn versions_are_found_by_time<T: Table + ?Sized>(table: &mut T) {
    for (i, at) in [1000, 2000, 2000, 5000].into_iter().enumerate() {
        table
            .commit(&batch("w", i as u64 + 1, at, rows(i as u64, 1, T0)))
            .unwrap();
    }
    // A commit stamped earlier than the latest takes the latest's time.
    table.commit(&batch("w", 9, 4000, rows(9, 1, T0))).unwrap();
    let times: Vec<i64> = table.history().unwrap().iter().map(|v| v.at_ms).collect();
    assert_eq!(times, [1000, 2000, 2000, 5000, 5000], "times never go back");
    assert_eq!(table.version_at(999), Ok(0), "before the first commit");
    assert_eq!(
        table.version_at(1000),
        Ok(1),
        "at a commit's time, that commit"
    );
    assert_eq!(table.version_at(1999), Ok(1));
    assert_eq!(
        table.version_at(2000),
        Ok(3),
        "the newest of two at one time"
    );
    assert_eq!(table.version_at(4999), Ok(3));
    assert_eq!(table.version_at(i64::MAX), Ok(5));
}
