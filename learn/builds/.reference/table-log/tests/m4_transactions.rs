//! Milestone 4: transactions, and optimistic concurrency.
//!
//! Run with `cargo test --test m4_transactions`.
//!
//! Two writers race without threads here: a transaction is a value, so a
//! test can begin two, commit one, then the other, in any order it
//! likes, and the store in memory can run a third writer's commit at the
//! exact request it chooses. The lesson's `DELETE` and `MERGE` are played
//! as its Python played them, and every pair of operations of the
//! lesson's matrix is tried on the same day and on two days. Last, real
//! threads race, and the tests ask only what must hold for every
//! interleaving.

mod common;

use std::collections::BTreeSet;
use std::sync::{Arc, Barrier, Mutex};
use std::thread;

use common::{
    DAY_07, DAY_08, DAY_09, MINUTE, Rng, Setup, T0, TempDir, adds, commit_info, removes, trip,
    trips, trips_schema,
};
use table_log::{
    Action, ConflictKind, Error, Failure, Field, Kind, Local, ManualClock, Op, Predicate, Protocol,
    Row, Store, Table, Transaction, Value, commit_path, decode_rows,
};

fn day(d: &str) -> Predicate {
    Predicate::Eq("dt".to_owned(), Value::from(d))
}

#[test]
fn an_append_writes_its_files_then_commits_the_next_version() {
    let setup = Setup::trips();
    setup.clock.set(T0 + MINUTE);
    let rows = vec![
        trip(1, "c17", "Gouda", 250, DAY_08),
        trip(2, "c41", "Delft", 180, DAY_07),
        trip(3, "c17", "Delft", 320, DAY_08),
    ];
    let mut tx = setup.table.begin().unwrap();
    assert_eq!(tx.snapshot().version(), 0);
    let written = tx.write(&rows, true).unwrap();
    // One file a day, in order of day; the files are on the store at once,
    // and no version names them yet.
    assert_eq!(written.len(), 2);
    assert_eq!(written[0].partition_values["dt"], DAY_07);
    assert_eq!(written[1].partition_values["dt"], DAY_08);
    for (file, dt) in written.iter().zip([DAY_07, DAY_08]) {
        assert!(
            file.path.starts_with(&format!("dt={dt}/part-")) && file.path.ends_with(".jsonl"),
            "{}",
            file.path
        );
        assert!(file.data_change);
        assert_eq!(file.modification_time, T0 + MINUTE);
        let bytes = setup.store.peek(&file.path).expect("the file is written");
        assert_eq!(file.size, bytes.len() as i64);
    }
    assert_ne!(written[0].path, written[1].path);
    let in_08 = decode_rows(&setup.store.peek(&written[1].path).unwrap()).unwrap();
    let without_dt = |r: &Row| {
        let mut r = r.clone();
        r.remove("dt");
        r
    };
    assert_eq!(
        in_08,
        [without_dt(&rows[0]), without_dt(&rows[2])],
        "the rows of the day, in order, without the partition column"
    );
    let stats = written[1].stats.as_ref().expect("statistics");
    assert_eq!(stats.num_records, 2);
    assert_eq!(stats.min_values["trip_id"], Value::Int(1));
    assert_eq!(stats.max_values["fare_cents"], Value::Int(320));
    assert!(!stats.null_count.contains_key("dt"), "no statistics on dt");
    assert_eq!(stats.null_count.len(), 4);
    assert_eq!(setup.table.snapshot().unwrap().files().count(), 0);

    let commit = tx.commit("WRITE").unwrap();
    assert_eq!((commit.version, commit.attempts), (1, 1));
    let actions = setup.commit(1);
    let info = commit_info(&actions);
    assert_eq!(
        (
            info.timestamp,
            info.operation.as_str(),
            info.read_version,
            info.is_blind_append
        ),
        (T0 + MINUTE, "WRITE", Some(0), true)
    );
    assert!(matches!(actions[0], Action::CommitInfo(_)));
    let mut paths: Vec<_> = written.iter().map(|f| f.path.as_str()).collect();
    paths.sort();
    assert_eq!(
        adds(&actions)
            .iter()
            .map(|a| a.path.as_str())
            .collect::<Vec<_>>(),
        paths,
        "the adds, in order of path"
    );
    assert_eq!(actions.len(), 3);
    let mut expected = rows.clone();
    expected.sort();
    assert_eq!(setup.rows(), expected);
    // Table::append is the same, in one call.
    let appended = setup
        .table
        .append(&[trip(4, "c1", "Delft", 90, DAY_09)])
        .unwrap();
    assert_eq!(appended.version, 2);
    assert_eq!(commit_info(&setup.commit(2)).operation, "WRITE");
    assert!(commit_info(&setup.commit(2)).is_blind_append);
}

#[test]
fn a_row_the_schema_refuses_writes_nothing() {
    let setup = Setup::trips();
    let good = trip(1, "c17", "Gouda", 250, DAY_08);
    let mut cases: Vec<Row> = Vec::new();
    let mut unknown = good.clone();
    unknown.insert("operator".to_owned(), Value::from("NS"));
    cases.push(unknown);
    let mut wrong = good.clone();
    wrong.insert("trip_id".to_owned(), Value::from("1"));
    cases.push(wrong);
    let mut wrong = good.clone();
    wrong.insert("station".to_owned(), Value::Int(3));
    cases.push(wrong);
    let mut missing = good.clone();
    missing.remove("dt");
    cases.push(missing);
    let mut null = good.clone();
    null.insert("dt".to_owned(), Value::Null);
    cases.push(null);
    let mut number = good.clone();
    number.insert("dt".to_owned(), Value::Int(20261208));
    cases.push(number);
    let mut boolean = good.clone();
    boolean.insert("fare_cents".to_owned(), Value::Bool(true));
    cases.push(boolean);
    for bad in cases {
        let mut tx = setup.table.begin().unwrap();
        let written = tx.write(&[good.clone(), bad.clone()], true);
        assert!(
            matches!(written, Err(Error::BadRow(_))),
            "{bad:?}: {written:?}"
        );
        assert_eq!(setup.data_files().len(), 0, "{bad:?}: a file was written");
    }
    // A null in a column that is not a partition column is a value.
    let mut nulls = good.clone();
    nulls.insert("station".to_owned(), Value::Null);
    nulls.remove("card_id");
    let mut tx = setup.table.begin().unwrap();
    assert_eq!(tx.write(&[nulls], true).unwrap().len(), 1);
    assert_eq!(tx.write(&[], true).unwrap().len(), 0, "no rows, no file");
}

#[test]
fn only_a_live_file_can_be_removed() {
    let setup = Setup::trips();
    let first = setup.table.append(&[trip(1, "c", "s", 1, DAY_08)]).unwrap();
    let file = setup
        .table
        .snapshot()
        .unwrap()
        .files()
        .next()
        .unwrap()
        .path
        .clone();
    let mut tx = setup.table.begin().unwrap();
    tx.remove(&file, true).unwrap();
    tx.commit("DELETE").unwrap();
    let mut tx = setup.table.begin().unwrap();
    for path in [file.as_str(), "dt=2026-12-08/never.jsonl"] {
        let removed = tx.remove(path, true);
        assert!(
            matches!(&removed, Err(Error::NotLive(p)) if p == path),
            "{path}: {removed:?}"
        );
    }
    assert_eq!(first.version, 1);
    let actions = setup.commit(2);
    assert_eq!(removes(&actions), [file.as_str()]);
    let Some(Action::Remove(r)) = actions.get(1) else {
        panic!("{actions:?}");
    };
    assert_eq!(
        r.deletion_timestamp,
        Some(commit_info(&actions).timestamp),
        "a remove is stamped with its commit's time"
    );
    assert!(!commit_info(&actions).is_blind_append);
}

#[test]
fn commit_timestamps_only_grow() {
    let setup = Setup::trips();
    setup.clock.set(T0 + 10 * MINUTE);
    setup.table.append(&[trip(1, "c", "s", 1, DAY_08)]).unwrap();
    // The clock goes back, or stands still.
    setup.clock.set(T0 + 5 * MINUTE);
    setup.table.append(&[trip(2, "c", "s", 1, DAY_08)]).unwrap();
    setup.table.append(&[trip(3, "c", "s", 1, DAY_08)]).unwrap();
    setup.clock.set(T0 + 20 * MINUTE);
    setup.table.append(&[trip(4, "c", "s", 1, DAY_08)]).unwrap();
    let stamps: Vec<i64> = (0..=4)
        .map(|v| commit_info(&setup.commit(v)).timestamp)
        .collect();
    assert_eq!(
        stamps,
        [
            T0,
            T0 + 10 * MINUTE,
            T0 + 10 * MINUTE + 1,
            T0 + 10 * MINUTE + 2,
            T0 + 20 * MINUTE
        ]
    );
}

/// Starts a transaction that appends one trip to `dt`.
fn appending(table: &Table, id: i64, dt: &str) -> Transaction {
    let mut tx = table.begin().unwrap();
    tx.write(&[trip(id, "c17", "Gouda", 250, dt)], true)
        .unwrap();
    tx
}

#[test]
fn a_loser_with_no_conflict_retries_after_the_newest_commit() {
    let setup = Setup::trips();
    let a = appending(&setup.table, 1, DAY_08);
    // Three commits land after A read version 0.
    for id in 2..5 {
        setup
            .table
            .append(&[trip(id, "c1", "Delft", 90, DAY_09)])
            .unwrap();
    }
    let files_before = setup.data_files();
    setup.store.take_requests();
    let commit = a.commit("WRITE").unwrap();
    assert_eq!(
        (commit.version, commit.attempts),
        (4, 2),
        "A tries 1, finds 1 to 3 taken, and tries 4: not 2, then 3"
    );
    let requests = setup.store.take_requests();
    let creates: Vec<&str> = requests
        .iter()
        .filter(|r| r.op == Op::PutIfAbsent)
        .map(|r| r.path.as_str())
        .collect();
    assert_eq!(creates, [commit_path(1), commit_path(4)]);
    assert_eq!(
        setup.data_files(),
        files_before,
        "no data file is written again"
    );
    assert_eq!(commit_info(&setup.commit(4)).read_version, Some(0));
    assert_eq!(setup.rows().len(), 4);
}

#[test]
fn a_commit_that_lands_during_a_retry_is_checked_too() {
    let setup = Setup::trips();
    let a = appending(&setup.table, 1, DAY_08);
    // While A is about to create version 1, B and C commit 1 and 2; while
    // A is about to create 3, after it checked them, D commits 3.
    let (b, store) = (setup.other(), setup.store.clone());
    setup.store.interrupt(
        |r| r.is(Op::PutIfAbsent, &commit_path(1)),
        move || {
            b.append(&[trip(2, "c", "s", 1, DAY_09)]).unwrap();
            b.append(&[trip(3, "c", "s", 1, DAY_09)]).unwrap();
        },
    );
    let d = setup.other();
    store.interrupt(
        |r| r.is(Op::PutIfAbsent, &commit_path(3)),
        move || {
            assert_eq!(
                d.append(&[trip(4, "c", "s", 1, DAY_07)]).unwrap().version,
                3
            );
        },
    );
    let commit = a.commit("WRITE").unwrap();
    assert_eq!((commit.version, commit.attempts), (4, 3));
    assert_eq!(setup.store.interrupts_waiting(), 0);
    assert_eq!(setup.versions(), [0, 1, 2, 3, 4]);
}

/// The table of the lesson's Python: a day of 7 December and a day of 8.
fn two_days() -> Setup {
    let setup = Setup::trips();
    let mut rng = Rng::new(9);
    setup.table.append(&trips(1, 4, DAY_07, &mut rng)).unwrap();
    setup.table.append(&trips(11, 4, DAY_07, &mut rng)).unwrap();
    setup.table.append(&trips(21, 4, DAY_08, &mut rng)).unwrap();
    setup.table.append(&trips(31, 4, DAY_08, &mut rng)).unwrap();
    setup
}

/// A `DELETE` of one trip of day `dt`: it reads the day, and rewrites the
/// day's first file without that trip.
fn deleting(table: &Table, dt: &str) -> Transaction {
    let mut tx = table.begin().unwrap();
    let files = tx.scan(&day(dt));
    let file = files.first().expect("a file in the day").clone();
    let mut rows = tx.read_file(&file).unwrap();
    rows.remove(0);
    tx.remove(&file.path, true).unwrap();
    tx.write(&rows, true).unwrap();
    tx
}

/// An `OPTIMIZE ... WHERE dt = ...`: it scans the day, reads its files
/// and writes them as one, changing no data. It read a predicate, and an
/// append into the day must still not stop it.
fn optimizing(table: &Table, dt: &str) -> Transaction {
    let mut tx = table.begin().unwrap();
    let files = tx.scan(&day(dt));
    let mut rows = Vec::new();
    for file in &files {
        rows.extend(tx.read_file(file).unwrap());
        tx.remove(&file.path, false).unwrap();
    }
    tx.write(&rows, false).unwrap();
    tx
}

/// An `ALTER TABLE ADD COLUMNS (operator STRING)`.
fn altering(table: &Table) -> Transaction {
    let mut tx = table.begin().unwrap();
    let mut metadata = tx.snapshot().metadata().clone();
    metadata
        .schema
        .fields
        .push(Field::new("operator", Kind::String));
    tx.set_metadata(metadata);
    tx
}

#[test]
fn the_lessons_delete_retries_and_its_merge_conflicts() {
    let setup = two_days();
    let delete = deleting(&setup.table, DAY_07);
    // A MERGE into 7 December: it reads the day and rewrites a file.
    let merge = deleting(&setup.table, DAY_07);
    // The stream appends twice to 8 December.
    setup
        .table
        .append(&[trip(41, "c", "s", 1, DAY_08)])
        .unwrap();
    setup
        .table
        .append(&[trip(42, "c", "s", 1, DAY_08)])
        .unwrap();
    let committed = delete.commit("DELETE").unwrap();
    assert_eq!(committed.version, 7);
    let failed = merge.commit("MERGE");
    assert!(
        matches!(
            failed,
            Err(Error::Conflict {
                kind: ConflictKind::ConcurrentAppend,
                version: 7
            })
        ),
        "the DELETE added a file in the day the MERGE read: {failed:?}"
    );
    assert_eq!(
        setup.versions(),
        (0..=7).collect::<Vec<_>>(),
        "nothing more"
    );
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Operation {
    Insert,
    Delete,
    Optimize,
    Alter,
}

fn start(table: &Table, op: Operation, dt: &str) -> Transaction {
    match op {
        Operation::Insert => appending(table, 99, dt),
        Operation::Delete => deleting(table, dt),
        Operation::Optimize => optimizing(table, dt),
        Operation::Alter => altering(table),
    }
}

#[test]
fn every_pair_of_the_lessons_matrix_ends_as_delta_would() {
    use ConflictKind::*;
    use Operation::*;
    let ops = [Insert, Delete, Optimize, Alter];
    // Rows: the second to commit; columns: the first.
    let same_day: [[Option<ConflictKind>; 4]; 4] = [
        [None, None, None, Some(MetadataChanged)],
        [
            Some(ConcurrentAppend),
            Some(ConcurrentAppend),
            Some(ConcurrentAppend),
            Some(MetadataChanged),
        ],
        [
            None,
            Some(ConcurrentDeleteRead),
            Some(ConcurrentDeleteRead),
            Some(MetadataChanged),
        ],
        [None, None, None, Some(MetadataChanged)],
    ];
    for (i, second) in ops.iter().enumerate() {
        for (j, first) in ops.iter().enumerate() {
            for same in [true, false] {
                let setup = two_days();
                let second_day = if same { DAY_08 } else { DAY_07 };
                let late = start(&setup.table, *second, second_day);
                let early = start(&setup.table, *first, DAY_08);
                assert_eq!(early.commit("FIRST").unwrap().version, 5);
                let expected = if same || *first == Alter {
                    same_day[i][j]
                } else {
                    None
                };
                match (late.commit("SECOND"), expected) {
                    (Ok(c), None) => assert_eq!(c.version, 6),
                    (Err(Error::Conflict { kind, version: 5 }), Some(want)) => {
                        assert_eq!(kind, want, "{second:?} after {first:?}, same day {same}")
                    }
                    (got, want) => panic!(
                        "{second:?} after {first:?}, same day {same}: expected {want:?}, got {got:?}"
                    ),
                }
            }
        }
    }
}

#[test]
fn removing_a_file_another_removed_conflicts() {
    // Both read the file: the second fails on reading it.
    let setup = two_days();
    let a = deleting(&setup.table, DAY_08);
    let b = deleting(&setup.table, DAY_08);
    a.commit("DELETE").unwrap();
    assert!(matches!(
        b.commit("DELETE"),
        Err(Error::Conflict {
            kind: ConflictKind::ConcurrentAppend,
            ..
        })
    ));
    // Removed without reading: the same file twice.
    let setup = two_days();
    let file = setup
        .table
        .snapshot()
        .unwrap()
        .files()
        .next()
        .unwrap()
        .path
        .clone();
    let mut a = setup.table.begin().unwrap();
    let mut b = setup.table.begin().unwrap();
    a.remove(&file, true).unwrap();
    b.remove(&file, true).unwrap();
    a.commit("DELETE").unwrap();
    assert!(matches!(
        b.commit("DELETE"),
        Err(Error::Conflict {
            kind: ConflictKind::ConcurrentDeleteDelete,
            version: 5
        })
    ));
    // Read, not scanned: the winner's removal of a file read.
    let setup = two_days();
    let file = setup
        .table
        .snapshot()
        .unwrap()
        .files()
        .next()
        .unwrap()
        .clone();
    let mut a = setup.table.begin().unwrap();
    let mut b = setup.table.begin().unwrap();
    a.remove(&file.path, true).unwrap();
    b.read_file(&file).unwrap();
    b.write(&[trip(50, "c", "s", 1, DAY_09)], true).unwrap();
    a.commit("DELETE").unwrap();
    assert!(matches!(
        b.commit("WRITE"),
        Err(Error::Conflict {
            kind: ConflictKind::ConcurrentDeleteRead,
            version: 5
        })
    ));
}

#[test]
fn a_change_of_protocol_fails_everyone_else() {
    let setup = two_days();
    let stream = appending(&setup.table, 60, DAY_09);
    let mut upgrade = setup.table.begin().unwrap();
    upgrade.set_protocol(Protocol {
        min_reader_version: 1,
        min_writer_version: 2,
    });
    upgrade.commit("UPGRADE PROTOCOL").unwrap();
    assert!(matches!(
        stream.commit("WRITE"),
        Err(Error::Conflict {
            kind: ConflictKind::ProtocolChanged,
            version: 5
        })
    ));
    // A protocol this crate cannot write: a writer refuses to begin, a
    // reader goes on.
    let mut upgrade = setup.table.begin().unwrap();
    upgrade.set_protocol(Protocol {
        min_reader_version: 1,
        min_writer_version: 7,
    });
    upgrade.commit("UPGRADE PROTOCOL").unwrap();
    assert!(matches!(
        setup.table.begin(),
        Err(Error::Unsupported {
            min_reader_version: 1,
            min_writer_version: 7
        })
    ));
    assert!(setup.table.snapshot().is_ok());
}

#[test]
fn a_store_that_fails_leaves_no_commit() {
    let setup = Setup::trips();
    let tx = appending(&setup.table, 1, DAY_08);
    setup
        .store
        .fail(|r| r.is(Op::PutIfAbsent, &commit_path(1)), Failure::Before);
    let failed = tx.commit("WRITE");
    assert!(matches!(failed, Err(Error::Io(_))), "{failed:?}");
    setup.store.heal();
    assert_eq!(setup.versions(), [0]);
    assert_eq!(
        setup.data_files().len(),
        1,
        "the data file is left for a vacuum"
    );
    assert_eq!(setup.table.snapshot().unwrap().files().count(), 0);
    // The next writer takes version 1.
    assert_eq!(
        setup
            .table
            .append(&[trip(2, "c", "s", 1, DAY_08)])
            .unwrap()
            .version,
        1
    );
    // A listing that fails after losing a race fails the commit too.
    let tx = appending(&setup.table, 3, DAY_08);
    setup.table.append(&[trip(4, "c", "s", 1, DAY_08)]).unwrap();
    setup.store.fail(|r| r.op == Op::List, Failure::Before);
    assert!(matches!(tx.commit("WRITE"), Err(Error::Io(_))));
    setup.store.heal();
    assert_eq!(setup.versions(), [0, 1, 2]);
}

/// The invariants of any interleaving of appends: versions without gaps,
/// each append's file once, every row once.
fn check_appends(
    setup_store: &dyn Store,
    table: &Table,
    writers: usize,
    each: usize,
    versions: Vec<u64>,
) {
    let total = writers * each;
    let latest = table.latest_version().unwrap();
    assert_eq!(latest, total as u64, "one version a commit");
    let distinct: BTreeSet<u64> = versions.iter().copied().collect();
    assert_eq!(
        distinct.len(),
        total,
        "two writers were told the same version"
    );
    assert_eq!(
        distinct,
        (1..=total as u64).collect(),
        "a version without a commit"
    );
    for v in 1..=latest {
        let path = commit_path(v);
        let actions = table_log::parse_commit(&path, &setup_store.get(&path).unwrap()).unwrap();
        assert_eq!(adds(&actions).len(), 1, "commit {v} is whole");
    }
    let snapshot = table.snapshot().unwrap();
    assert_eq!(snapshot.files().count(), total, "a file lost or doubled");
    let rows = table.read(&snapshot, &Predicate::True).unwrap();
    let ids: BTreeSet<i64> = rows
        .iter()
        .map(|r| match r["trip_id"] {
            Value::Int(id) => id,
            _ => panic!("{r:?}"),
        })
        .collect();
    assert_eq!(ids.len(), total, "a row lost or doubled");
}

fn race(table: &Table, writers: usize, each: usize) -> (Vec<u64>, u32) {
    let start = Arc::new(Barrier::new(writers));
    let found = Arc::new(Mutex::new((Vec::new(), 0)));
    let handles: Vec<_> = (0..writers)
        .map(|w| {
            let table = table.clone();
            let start = start.clone();
            let found = found.clone();
            thread::spawn(move || {
                start.wait();
                for i in 0..each {
                    let id = (w * 1_000 + i) as i64;
                    let commit = table.append(&[trip(id, "c", "s", 1, DAY_09)]).unwrap();
                    let mut found = found.lock().unwrap();
                    found.0.push(commit.version);
                    found.1 += commit.attempts;
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().expect("a writer");
    }
    let found = found.lock().unwrap();
    (found.0.clone(), found.1)
}

#[test]
fn threads_racing_in_memory_lose_nothing() {
    let setup = Setup::trips();
    let (versions, attempts) = race(&setup.table, 8, 25);
    check_appends(setup.store.as_ref(), &setup.table, 8, 25, versions);
    assert!(attempts >= 200);
}

#[test]
fn threads_racing_on_a_disk_lose_nothing() {
    let dir = TempDir::new("race");
    let clock = Arc::new(ManualClock::new(T0));
    let store: Arc<dyn Store> = Arc::new(Local::new(dir.path()).unwrap());
    let table = Table::create(
        store.clone(),
        clock.clone(),
        trips_schema(),
        &["dt"],
        Default::default(),
    )
    .unwrap();
    let (versions, _) = race(&table, 4, 10);
    check_appends(store.as_ref(), &table, 4, 10, versions);
}
