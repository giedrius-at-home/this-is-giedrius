//! Milestone 2: the table's contract, on the table in one directory, and
//! what a directory adds: the table outlives the process, several handles
//! share it, and a crash leaves nothing a reader can see.
//!
//! Run with `cargo test --test m2_table`.

mod common;

use platform::contract::table::{all_rows, batch, rows};
use platform::{Commit, DirTable, Error, Held, Table, TempDir, TimeRange};

// The contract, one test for each clause, on a table in a new folder.
platform::table_contract!(Held::in_dir("table", DirTable::create));

const T0: i64 = 1_796_688_000;

#[test]
fn a_table_is_created_once_and_opened_after() {
    let dir = TempDir::new("table-create");
    assert!(
        matches!(DirTable::open(dir.path()), Err(Error::NoFile(_))),
        "no table to open yet"
    );
    let mut table = DirTable::create(dir.path()).unwrap();
    table.commit(&batch("w", 1, 1, rows(1, 3, T0))).unwrap();
    assert!(
        matches!(DirTable::create(dir.path()), Err(Error::Conflict(_))),
        "creating a table over a table"
    );
    assert_eq!(table.latest(), Ok(1), "and the table is untouched");
}

#[test]
fn a_table_opened_again_is_the_same_table() {
    let dir = TempDir::new("table-reopen");
    let mut table = DirTable::create(dir.path()).unwrap();
    for i in 0..5 {
        table
            .commit(&batch("w", i + 1, 100 * i as i64, rows(10 * i, 4, T0)))
            .unwrap();
    }
    table.commit(&batch("v", 3, 900, Vec::new())).unwrap();
    let history = table.history().unwrap();
    let rows3 = all_rows(&table, 3);
    // Opened again, as by a process that starts after this one ends.
    let table = DirTable::open(dir.path()).unwrap();
    assert_eq!(table.history().unwrap(), history, "the same history");
    assert_eq!(all_rows(&table, 3), rows3, "the same rows at version 3");
    assert_eq!(table.sequence("w"), Ok(Some(5)));
    assert_eq!(table.sequence("v"), Ok(Some(3)));
}

#[test]
fn two_handles_on_one_directory_never_lose_a_commit() {
    let dir = TempDir::new("table-two");
    let mut a = DirTable::create(dir.path()).unwrap();
    let mut b = DirTable::open(dir.path()).unwrap();
    assert_eq!(a.latest(), Ok(0));
    assert_eq!(b.latest(), Ok(0), "b has looked at the empty table");
    assert_eq!(
        a.commit(&batch("a", 1, 1, rows(1, 2, T0))),
        Ok(Commit::New { version: 1 })
    );
    assert_eq!(
        b.commit(&batch("b", 1, 2, rows(3, 2, T0))),
        Ok(Commit::New { version: 2 }),
        "b's commit becomes version 2, not a second version 1"
    );
    assert_eq!(a.latest(), Ok(2), "a sees b's commit");
    assert_eq!(all_rows(&a, 2).len(), 4);
    assert_eq!(
        b.commit(&batch("a", 1, 3, rows(1, 2, T0))),
        Ok(Commit::Skipped { have: 1 }),
        "a's batch sent through b is still a's, and in already"
    );
}

#[test]
fn what_a_crash_leaves_behind_is_ignored() {
    let dir = TempDir::new("table-crash");
    let mut table = DirTable::create(dir.path()).unwrap();
    table.commit(&batch("w", 1, 1, rows(1, 2, T0))).unwrap();
    // A writer that died after writing its data file, and one that died
    // while writing its commit, before linking it to its name.
    std::fs::write(
        dir.path().join("data").join("part-stray.rows"),
        b"99,,1,1796688000,in\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("_log").join(".half.tmp"), b"at_ms=5\nwri").unwrap();
    let table = DirTable::open(dir.path()).unwrap();
    assert_eq!(table.latest(), Ok(1), "no version from the stray files");
    assert_eq!(all_rows(&table, 1).len(), 2, "and no rows");
    let mut table = table;
    assert_eq!(
        table.commit(&batch("w", 2, 2, rows(5, 1, T0))),
        Ok(Commit::New { version: 2 })
    );
}

#[test]
fn a_commit_file_is_never_rewritten() {
    let dir = TempDir::new("table-immutable");
    let mut table = DirTable::create(dir.path()).unwrap();
    table.commit(&batch("w", 1, 1, rows(1, 2, T0))).unwrap();
    let first = dir.path().join("_log").join("00000000000000000001.commit");
    let bytes = std::fs::read(&first).expect("version 1's commit file, by its name");
    for i in 2..10 {
        table
            .commit(&batch("w", i, i as i64, rows(i, 1, T0)))
            .unwrap();
        table
            .commit(&batch("w", i, i as i64, rows(i, 1, T0)))
            .unwrap();
    }
    assert_eq!(
        std::fs::read(&first).unwrap(),
        bytes,
        "version 1 is as it was"
    );
    let commits = std::fs::read_dir(dir.path().join("_log"))
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".commit")
        })
        .count();
    assert_eq!(
        commits, 9,
        "one commit file a version, skipped batches none"
    );
}

#[test]
fn a_damaged_data_file_is_an_error_not_a_row() {
    let dir = TempDir::new("table-damaged");
    let mut table = DirTable::create(dir.path()).unwrap();
    table.commit(&batch("w", 1, 1, rows(1, 2, T0))).unwrap();
    let s = table.snapshot(1).unwrap();
    std::fs::write(dir.path().join("data").join(&s.files[0]), b"not,a,row\n").unwrap();
    assert!(matches!(
        table.scan(&s, &s.files[0], TimeRange::ALL),
        Err(Error::Corrupt(_))
    ));
}

#[test]
fn a_week_of_batches_reads_back_by_version_and_by_time() {
    let dir = TempDir::new("table-week");
    let mut table = DirTable::create(dir.path()).unwrap();
    let events = common::checkins(2, common::start(), 168, 0);
    // A commit an hour, at the end of the hour.
    let mut versions = Vec::new();
    for (h, chunk) in events
        .chunk_by(|a, b| {
            (a.event_time - common::start()) / 3600 == (b.event_time - common::start()) / 3600
        })
        .enumerate()
    {
        let at_ms = (common::start() + 3600 * (h as i64 + 1)) * 1000;
        table
            .commit(&batch("w", h as u64 + 1, at_ms, chunk.to_vec()))
            .unwrap();
        versions.push((at_ms, table.latest().unwrap(), chunk.len()));
    }
    assert_eq!(common::table_rows(&table), events, "every row, in order");
    let (at, v, _) = versions[47];
    assert_eq!(table.version_at(at), Ok(v));
    assert_eq!(table.version_at(at + 3_599_999), Ok(v));
    let want: usize = versions[..48].iter().map(|x| x.2).sum();
    assert_eq!(all_rows(&table, v).len(), want, "two days in");
}
