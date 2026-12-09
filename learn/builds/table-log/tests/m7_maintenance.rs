//! Milestone 7: compaction and vacuum.
//!
//! Run with `cargo test --test m7_maintenance`.
//!
//! Compaction must pack small files by the bin rule, change no row, and
//! survive a stream appending while it runs. Vacuum must delete exactly
//! the files whose tombstones, or whose own age when no action names
//! them, are older than the horizon, and so leave every version inside
//! the retention readable; the clock is the test's.

mod common;

use std::collections::BTreeSet;

use common::{DAY, DAY_07, DAY_08, HOUR, Rng, Setup, T0, adds, commit_info, removes, trip, trips};
use table_log::{
    ConflictKind, Error, MIN_RETENTION_MS, Op, Predicate, Store, Vacuum, Value, commit_path, row,
};

/// One file of one trip, each the same size, `n` of them in day `dt`.
fn equal_files(setup: &Setup, n: i64, dt: &str) {
    for i in 0..n {
        setup
            .table
            .append(&[trip(1_000 + i, "c00", "Delft", 100, dt)])
            .unwrap();
    }
}

#[test]
fn small_files_are_packed_into_bins_of_the_target() {
    let setup = Setup::trips();
    equal_files(&setup, 5, DAY_08);
    let before = setup.rows();
    let old = setup.table.snapshot().unwrap();
    let size = old.files().next().unwrap().size as u64;
    let paths: Vec<String> = old.files().map(|f| f.path.clone()).collect();
    // Two files fit a bin of 2.5 sizes, three do not: bins of the first
    // two, the next two, and the fifth alone, which is left as it is.
    let report = setup.table.optimize(size * 5 / 2).unwrap();
    assert_eq!(
        (report.version, report.files_removed, report.files_added),
        (Some(6), 4, 2)
    );
    assert_eq!(report.bytes_written, 4 * size);
    let actions = setup.commit(6);
    let info = commit_info(&actions);
    assert_eq!(
        (info.operation.as_str(), info.is_blind_append),
        ("OPTIMIZE", false)
    );
    assert_eq!(
        removes(&actions),
        paths[..4].iter().map(String::as_str).collect::<Vec<_>>()
    );
    for action in &actions {
        match action {
            table_log::Action::Add(a) => {
                assert!(!a.data_change);
                assert_eq!(
                    a.size as u64,
                    2 * size,
                    "a bin's file is its files together"
                );
            }
            table_log::Action::Remove(r) => assert!(!r.data_change),
            _ => {}
        }
    }
    assert_eq!(setup.rows(), before, "no row changed");
    let snapshot = setup.table.snapshot().unwrap();
    assert_eq!(snapshot.files().count(), 3);
    assert!(
        snapshot.file(&paths[4]).is_some(),
        "the fifth is left alone"
    );
    // The rows of a bin keep the order of its files, in order of path.
    let id_of = |path: &String| {
        old.file(path).unwrap().stats.as_ref().unwrap().min_values["trip_id"].clone()
    };
    let ids: BTreeSet<Vec<Value>> = adds(&actions)
        .into_iter()
        .map(|a| {
            let rows = setup.table.read_file(a).unwrap();
            rows.iter().map(|r| r["trip_id"].clone()).collect()
        })
        .collect();
    assert_eq!(
        ids,
        [
            vec![id_of(&paths[0]), id_of(&paths[1])],
            vec![id_of(&paths[2]), id_of(&paths[3])]
        ]
        .into()
    );
    // The same target again: each file is now 2 sizes or 1, and a bin of
    // 2 + 1 would pass 2.5 sizes. Nothing to pack.
    let again = setup.table.optimize(size * 5 / 2).unwrap();
    assert_eq!((again.version, again.files_removed), (None, 0));
    assert_eq!(setup.versions().len(), 7);
    // A target at the total takes all three.
    let all = setup.table.optimize(size * 5).unwrap();
    assert_eq!((all.files_removed, all.files_added), (3, 1));
    assert_eq!(setup.rows(), before);
}

#[test]
fn files_at_the_target_and_other_partitions_are_left_apart() {
    let setup = Setup::trips();
    equal_files(&setup, 3, DAY_07);
    equal_files(&setup, 3, DAY_08);
    let size = setup.table.snapshot().unwrap().files().next().unwrap().size as u64;
    // A target of one file's size: no file is smaller, nothing moves.
    assert_eq!(setup.table.optimize(size).unwrap().version, None);
    let report = setup.table.optimize(size * 10).unwrap();
    assert_eq!((report.files_removed, report.files_added), (6, 2));
    let snapshot = setup.table.snapshot().unwrap();
    let days: BTreeSet<&str> = snapshot
        .files()
        .map(|f| f.partition_values["dt"].as_str())
        .collect();
    assert_eq!(
        days,
        [DAY_07, DAY_08].into(),
        "one file a day, never two days in one"
    );
    assert_eq!(setup.rows().len(), 6);
}

#[test]
fn compaction_survives_a_stream_appending_to_the_same_day() {
    let setup = Setup::trips();
    equal_files(&setup, 4, DAY_08);
    let stream = setup.other();
    setup.store.interrupt(
        |r| r.is(Op::PutIfAbsent, &commit_path(5)),
        move || {
            stream
                .append(&[trip(5_000, "c1", "Gouda", 300, DAY_08)])
                .unwrap();
        },
    );
    let report = setup.table.optimize(1 << 20).unwrap();
    assert_eq!(
        report.version,
        Some(6),
        "it lost version 5, and committed 6"
    );
    assert_eq!(setup.store.interrupts_waiting(), 0);
    let snapshot = setup.table.snapshot().unwrap();
    assert_eq!(
        snapshot.files().count(),
        2,
        "the packed file and the stream's"
    );
    assert_eq!(setup.rows().len(), 5);
}

#[test]
fn compaction_loses_to_a_delete_of_a_file_it_packs() {
    let setup = Setup::trips();
    equal_files(&setup, 4, DAY_08);
    let other = setup.other();
    setup.store.interrupt(
        |r| r.is(Op::PutIfAbsent, &commit_path(5)),
        move || {
            other
                .delete(&Predicate::Eq("trip_id".to_owned(), Value::Int(1_002)))
                .unwrap();
        },
    );
    let lost = setup.table.optimize(1 << 20);
    assert!(
        matches!(
            lost,
            Err(Error::Conflict {
                kind: ConflictKind::ConcurrentDeleteRead,
                version: 5
            })
        ),
        "{lost:?}"
    );
    assert_eq!(setup.rows().len(), 3, "the delete stands");
}

#[test]
fn a_vacuum_under_a_week_needs_force() {
    assert_eq!(MIN_RETENTION_MS, 7 * DAY);
    let setup = Setup::trips();
    let refused = setup.table.vacuum(7 * DAY - 1, false);
    assert!(
        matches!(
            refused,
            Err(Error::RetentionTooShort {
                retention_ms,
                minimum_ms
            }) if retention_ms == 7 * DAY - 1 && minimum_ms == 7 * DAY
        ),
        "{refused:?}"
    );
    assert_eq!(
        setup.table.vacuum(7 * DAY, false).unwrap(),
        Vacuum::default()
    );
    assert_eq!(setup.table.vacuum(0, true).unwrap(), Vacuum::default());
}

#[test]
fn a_vacuum_deletes_old_tombstones_and_old_untracked_files_only() {
    let setup = Setup::trips();
    let one = |id: i64| [trip(id, "c", "s", 1, DAY_08)];
    // Five files: a stays live; b is removed on day 1, c on day 2, f on
    // day 3 exactly, g on day 5.
    for id in 0..5 {
        setup.table.append(&one(id)).unwrap();
    }
    let path_of = |id: i64| {
        let snapshot = setup.table.snapshot().unwrap();
        snapshot
            .files()
            .find(|f| f.stats.as_ref().unwrap().min_values["trip_id"] == Value::Int(id))
            .unwrap()
            .path
            .clone()
    };
    let (a, b, c, f, g) = (path_of(0), path_of(1), path_of(2), path_of(3), path_of(4));
    for (path, day) in [(&b, 1), (&c, 2), (&f, 3), (&g, 5)] {
        setup.clock.set(T0 + day * DAY);
        let mut tx = setup.table.begin().unwrap();
        tx.remove(path, true).unwrap();
        tx.commit("DELETE").unwrap();
    }
    // Two files no action names: a failed job's on day 1, and one being
    // written right now.
    setup
        .store
        .plant("dt=2026-12-08/part-dead.jsonl", b"{}\n", T0 + DAY);
    setup
        .store
        .plant("dt=2026-12-08/part-young.jsonl", b"{}\n{}\n", T0 + 9 * DAY);
    let log_before: Vec<String> = setup
        .store
        .paths()
        .into_iter()
        .filter(|p| p.starts_with("_delta_log/"))
        .collect();
    let sizes = |paths: &[&String]| -> u64 {
        paths
            .iter()
            .map(|p| setup.store.peek(p).unwrap().len() as u64)
            .sum()
    };
    // Ten days in, a retention of a week: the horizon is day 3.
    setup.clock.set(T0 + 10 * DAY);
    let dead = "dt=2026-12-08/part-dead.jsonl".to_owned();
    let expected_bytes = sizes(&[&b, &c, &dead]);
    let report = setup.table.vacuum(7 * DAY, false).unwrap();
    let mut expected = vec![b.clone(), c.clone(), dead];
    expected.sort();
    assert_eq!(report.deleted, expected);
    assert_eq!(report.bytes_freed, expected_bytes);
    for kept in [&a, &f, &g] {
        assert!(setup.store.peek(kept).is_some(), "{kept} was deleted");
    }
    assert!(setup.store.peek("dt=2026-12-08/part-young.jsonl").is_some());
    let log_after: Vec<String> = setup
        .store
        .paths()
        .into_iter()
        .filter(|p| p.starts_with("_delta_log/"))
        .collect();
    assert_eq!(log_before, log_after, "the log is never touched");
    // Every vacuum request was a listing or a delete of a data file.
    setup.store.take_requests();
    setup.table.vacuum(0, true).unwrap();
    for request in setup.store.take_requests() {
        if request.op == Op::Delete {
            assert!(!request.path.starts_with("_delta_log/"), "{request:?}");
        }
    }
    let left: BTreeSet<String> = setup.data_files().into_iter().collect();
    assert_eq!(
        left,
        [a].into(),
        "with no retention, only the live file stays"
    );
}

#[test]
fn every_version_inside_the_retention_stays_readable() {
    for retention in [6 * HOUR, DAY, 30 * HOUR] {
        let setup = Setup::trips();
        let mut rng = Rng::new(51);
        for f in 0..10 {
            setup
                .table
                .append(&trips(f * 10, 10, DAY_08, &mut rng))
                .unwrap();
        }
        // Two days of hourly updates, each rewriting one file of ten.
        for hour in 1..=48 {
            setup.clock.set(T0 + hour * HOUR);
            let first = (hour % 10) * 10;
            setup
                .table
                .update(
                    &Predicate::Eq("trip_id".to_owned(), Value::Int(first)),
                    &row([("fare_cents", Value::Int(hour))]),
                )
                .unwrap();
        }
        let now = T0 + 48 * HOUR + 30 * common::MINUTE;
        setup.clock.set(now);
        let horizon = now - retention;
        let latest = setup.table.latest_version().unwrap();
        let tombstones: Vec<(String, i64)> = setup
            .table
            .snapshot()
            .unwrap()
            .tombstones()
            .map(|t| (t.path.clone(), t.deletion_timestamp.unwrap()))
            .collect();
        let report = setup.table.vacuum(retention, true).unwrap();
        let expected: Vec<String> = tombstones
            .iter()
            .filter(|(_, at)| *at < horizon)
            .map(|(p, _)| p.clone())
            .collect();
        assert_eq!(report.deleted, expected, "retention {retention}");
        let mut readable = 0;
        for version in 0..=latest {
            let snapshot = setup.table.snapshot_at(version).unwrap();
            let whole = snapshot
                .files()
                .all(|f| setup.store.peek(&f.path).is_some());
            if snapshot.timestamp() >= horizon {
                assert!(
                    whole,
                    "version {version} is inside the retention and lost a file"
                );
                readable += 1;
            }
        }
        assert_eq!(
            readable as i64,
            (retention - 30 * common::MINUTE) / HOUR + 1
        );
    }
}

#[test]
fn a_reader_of_a_vacuumed_version_finds_its_files_gone() {
    let setup = Setup::trips();
    setup.table.append(&[trip(1, "c", "s", 1, DAY_08)]).unwrap();
    let old = setup.table.snapshot().unwrap();
    setup.clock.advance(HOUR);
    setup
        .table
        .update(
            &Predicate::Eq("trip_id".to_owned(), Value::Int(1)),
            &row([("fare_cents", Value::Int(2))]),
        )
        .unwrap();
    // An hour after the removal is not before a horizon of an hour.
    setup.clock.advance(HOUR);
    assert!(setup.table.vacuum(HOUR, true).unwrap().deleted.is_empty());
    setup.clock.advance(1);
    let report = setup.table.vacuum(HOUR, true).unwrap();
    assert_eq!(report.deleted.len(), 1);
    match setup.table.read(&old, &Predicate::True) {
        Err(Error::Io(e)) => assert_eq!(e.kind(), std::io::ErrorKind::NotFound),
        other => panic!("expected NotFound: {other:?}"),
    }
    // The log still replays it: time travel fails at the data, not the log.
    assert_eq!(setup.table.snapshot_at(1).unwrap(), old);
    assert_eq!(setup.rows().len(), 1);
    assert!(setup.store.get(&commit_path(1)).is_ok());
}
