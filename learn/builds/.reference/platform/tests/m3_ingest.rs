//! Milestone 3: the ingest loop, from the log to the table, effectively
//! once under every crash point the fault wrapper can inject.
//!
//! Run with `cargo test --test m3_ingest`.

mod common;

use common::{assert_each_once, checkins, key_counts, send, start, table_rows};
use platform::{
    CheckIn, DirTable, Error, EventLog, Faults, Faulty, Ingest, MemLog, Table, TempDir, WINDOW_S,
    When, writer_id,
};

const NOW: i64 = 1_797_000_000_000;

/// Check-ins of `hours` hours from the start, sent to a log of four
/// partitions with some sent twice and some broken.
fn fed(hours: i64, dup_every: usize, bad_every: usize) -> (MemLog, Vec<CheckIn>, usize) {
    let events = checkins(3, start(), hours, 0);
    let mut log = MemLog::new(4);
    let bad = send(&mut log, &events, dup_every, bad_every);
    (log, events, bad)
}

#[test]
fn the_writer_id_is_one_for_each_partition() {
    assert_eq!(writer_id(0), "drukte-writer/checkins/0");
    assert_eq!(writer_id(3), "drukte-writer/checkins/3");
}

#[test]
fn every_event_reaches_the_table_once() {
    let (log, events, _) = fed(24, 0, 0);
    let dir = TempDir::new("ingest-clean");
    let mut table = DirTable::create(dir.path()).unwrap();
    let mut ingest = Ingest::start(&log, &table, 50).unwrap();
    assert_eq!(
        ingest.positions(),
        [0, 0, 0, 0],
        "an empty table starts at 0"
    );
    let steps = ingest.catch_up(&log, &mut table, NOW, 1000).unwrap();
    assert!(!steps.is_empty());
    assert_each_once(&table, &events, "a clean run");
    assert_eq!(ingest.lag(&log), Ok(0));
    for p in 0..4 {
        assert_eq!(
            ingest.positions()[p as usize],
            log.end_offset(p).unwrap(),
            "partition {p} is read to its end"
        );
    }
    let again = ingest.step(&log, &mut table, NOW).unwrap();
    assert_eq!(again.partition, None, "nothing more to read");
    assert_eq!(again.read, 0);
}

#[test]
fn a_batch_is_one_partition_and_at_most_the_batch_size() {
    let (log, _, _) = fed(12, 0, 0);
    let dir = TempDir::new("ingest-batch");
    let mut table = DirTable::create(dir.path()).unwrap();
    let mut ingest = Ingest::start(&log, &table, 7).unwrap();
    let steps = ingest.catch_up(&log, &mut table, NOW, 10_000).unwrap();
    for step in &steps {
        assert!(step.read <= 7, "a batch of {} records", step.read);
        let p = step
            .partition
            .expect("a step that read names its partition");
        for row in &step.rows {
            assert_eq!(platform::partition_for(row.station_id, 4), p);
        }
    }
    // The partitions take turns.
    let first: Vec<u32> = steps.iter().take(4).filter_map(|s| s.partition).collect();
    assert_eq!(first, [0, 1, 2, 3], "round the partitions, from 0");
    assert_eq!(
        steps.len(),
        table.history().unwrap().len(),
        "a version a step"
    );
}

#[test]
fn the_sequence_is_the_next_offset_and_the_table_holds_the_position() {
    let (log, _, _) = fed(6, 0, 0);
    let dir = TempDir::new("ingest-sequence");
    let mut table = DirTable::create(dir.path()).unwrap();
    let mut ingest = Ingest::start(&log, &table, 10).unwrap();
    for _ in 0..6 {
        ingest.step(&log, &mut table, NOW).unwrap();
    }
    for v in table.history().unwrap() {
        let p: u32 = v.writer.rsplit('/').next().unwrap().parse().unwrap();
        assert_eq!(v.writer, writer_id(p));
        let end = log.end_offset(p).unwrap();
        assert!(
            v.sequence.is_multiple_of(10) || v.sequence == end,
            "batches of 10 end at offsets 10, 20, … or at the end, not {}",
            v.sequence
        );
    }
    let positions = ingest.positions().to_vec();
    // A new writer, as after a restart; the old one is never used again.
    let restarted = Ingest::start(&log, &table, 10).unwrap();
    assert_eq!(
        restarted.positions(),
        positions,
        "a new writer starts where the table says, with no offset of its own"
    );
}

#[test]
fn a_check_in_sent_twice_is_committed_once_and_counted() {
    let (log, events, _) = fed(24, 9, 0);
    let dir = TempDir::new("ingest-dup");
    let mut table = DirTable::create(dir.path()).unwrap();
    let mut ingest = Ingest::start(&log, &table, 5).unwrap();
    let steps = ingest.catch_up(&log, &mut table, NOW, 10_000).unwrap();
    let duplicates: u64 = steps.iter().map(|s| s.duplicates).sum();
    assert_eq!(
        duplicates,
        (events.len() / 9) as u64,
        "every second sending counted"
    );
    assert_each_once(&table, &events, "with duplicates");
}

#[test]
fn a_duplicate_is_caught_across_a_restart() {
    // Batches of 1: the second sending is always in the batch after the
    // first, and a new writer must know the key from the table.
    let (log, events, _) = fed(4, 1, 0);
    let dir = TempDir::new("ingest-dup-restart");
    let mut table = DirTable::create(dir.path()).unwrap();
    for _ in 0..10_000 {
        let mut ingest = Ingest::start(&log, &table, 1).unwrap();
        if ingest
            .step(&log, &mut table, NOW)
            .unwrap()
            .partition
            .is_none()
        {
            break;
        }
    }
    assert_each_once(&table, &events, "a new writer for every batch");
}

#[test]
fn the_window_is_an_hour_of_event_time() {
    let mut log = MemLog::new(1);
    let at = |trip: u64, t: i64| CheckIn {
        trip_id: trip,
        card_id: None,
        station_id: 0,
        event_time: t,
        kind: platform::Kind::In,
    };
    let t = start();
    for e in [
        at(1, t),
        at(2, t + WINDOW_S),
        at(1, t), // within the hour of the newest: dropped
        at(3, t + WINDOW_S + 1),
        at(1, t), // now more than an hour before the newest: forgotten
    ] {
        platform::produce(&mut log, &e).unwrap();
    }
    let dir = TempDir::new("ingest-window");
    let mut table = DirTable::create(dir.path()).unwrap();
    let mut ingest = Ingest::start(&log, &table, 1).unwrap();
    let steps = ingest.catch_up(&log, &mut table, NOW, 10).unwrap();
    let dropped: Vec<u64> = steps.iter().map(|s| s.duplicates).collect();
    assert_eq!(dropped, [0, 0, 1, 0, 0]);
    assert_eq!(
        key_counts(&table_rows(&table))[&(1, platform::Kind::In)],
        2,
        "a check-in sent again more than an hour of event time later is a row again: the window's limit"
    );
}

#[test]
fn a_broken_record_is_quarantined_with_where_it_came_from() {
    let (log, events, bad) = fed(24, 0, 25);
    let dir = TempDir::new("ingest-bad");
    let mut table = DirTable::create(dir.path()).unwrap();
    let mut ingest = Ingest::start(&log, &table, 40).unwrap();
    let steps = ingest.catch_up(&log, &mut table, NOW, 10_000).unwrap();
    let quarantined: Vec<_> = steps.iter().flat_map(|s| s.quarantined.clone()).collect();
    assert_eq!(
        quarantined.len(),
        bad,
        "every broken record, and only those"
    );
    for q in &quarantined {
        let entry = &log.read(q.partition, q.offset, 1).unwrap()[0];
        assert!(
            CheckIn::decode(&entry.value).is_err(),
            "{q:?} names a record that is not broken"
        );
        assert!(!q.reason.is_empty(), "the reason is kept");
    }
    for step in &steps {
        assert_eq!(
            step.read,
            step.rows.len() as u64 + step.duplicates + step.quarantined.len() as u64,
            "rows + duplicates + quarantined = the records read"
        );
    }
    assert_each_once(&table, &events, "with broken records");
}

#[test]
fn a_failed_step_leaves_the_writer_as_it_was() {
    let (log, events, _) = fed(6, 0, 0);
    let dir = TempDir::new("ingest-retry");
    let faults = Faults::new();
    let mut table = Faulty::new(
        DirTable::create(dir.path()).unwrap(),
        faults.clone(),
        "table",
    );
    let mut ingest = Ingest::start(&log, &table, 10).unwrap();
    let positions = ingest.positions().to_vec();
    faults.down("table", true);
    assert!(matches!(
        ingest.step(&log, &mut table, NOW),
        Err(Error::Injected { .. })
    ));
    assert_eq!(ingest.positions(), positions, "the position does not move");
    faults.down("table", false);
    ingest.catch_up(&log, &mut table, NOW, 10_000).unwrap();
    assert_each_once(table.inner(), &events, "after a failed step");
}

#[test]
fn a_commit_whose_answer_was_lost_is_skipped_when_retried() {
    let (log, events, _) = fed(6, 0, 0);
    let dir = TempDir::new("ingest-lost-answer");
    let faults = Faults::new();
    let mut table = Faulty::new(
        DirTable::create(dir.path()).unwrap(),
        faults.clone(),
        "table",
    );
    let mut ingest = Ingest::start(&log, &table, 10).unwrap();
    // The next call is the step's commit: done, and its answer lost.
    faults.fail(faults.calls() + 1, When::After);
    assert!(ingest.step(&log, &mut table, NOW).is_err());
    assert_eq!(table.inner().latest(), Ok(1), "the commit is in the table");
    let step = ingest.step(&log, &mut table, NOW).unwrap();
    assert_eq!(step.partition, Some(0), "the same batch again");
    assert_eq!(table.inner().latest(), Ok(1), "and the table adds nothing");
    ingest.catch_up(&log, &mut table, NOW, 10_000).unwrap();
    assert_each_once(table.inner(), &events, "after a lost answer");
}

/// Start a writer and step it until the log is read to its end: `Ok(true)`,
/// or `Ok(false)` if 1 000 steps did not do it.
fn until_caught_up(log: &Faulty<MemLog>, table: &mut Faulty<DirTable>) -> Result<bool, Error> {
    let mut ingest = Ingest::start(log, table, 6)?;
    for _ in 0..1000 {
        if ingest.step(log, table, NOW)?.partition.is_none() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Run the writer over `log` into a new table until it is caught up,
/// with the table and the log behind one plan of faults; after any error,
/// the writer is dropped and a new one started on a table opened again,
/// as after a crash of the process.
fn run_with_crashes(log: &MemLog, faults: &Faults, dir: &TempDir) -> Result<u32, Error> {
    let mut crashes = 0;
    let wrapped_log = Faulty::new(log.clone(), faults.clone(), "log");
    for _ in 0..200 {
        let mut table = Faulty::new(DirTable::open(dir.path())?, faults.clone(), "table");
        let attempt = until_caught_up(&wrapped_log, &mut table);
        match attempt {
            Ok(true) => return Ok(crashes),
            Ok(false) => panic!("not caught up in 1000 steps"),
            Err(Error::Injected { .. }) => crashes += 1,
            Err(e) => return Err(e),
        }
    }
    panic!("not caught up after 200 restarts");
}

#[test]
fn every_crash_point_leaves_each_event_once() {
    // Two hours of check-ins, some sent twice and some broken: enough for
    // a few batches in each partition.
    let (log, events, _) = fed(2, 7, 11);
    // A clean run counts the calls: each is a point where a crash can
    // strike, before its effect or after it.
    let clean = Faults::new();
    let dir = TempDir::new("ingest-crash-clean");
    DirTable::create(dir.path()).unwrap();
    assert_eq!(run_with_crashes(&log, &clean, &dir), Ok(0));
    let calls = clean.calls();
    assert!(calls >= 20, "a run of {calls} calls");
    let mut tried = 0;
    for call in 1..=calls {
        for when in [When::Before, When::After] {
            let dir = TempDir::new("ingest-crash");
            DirTable::create(dir.path()).unwrap();
            let faults = Faults::new();
            faults.fail(call, when);
            let crashes = run_with_crashes(&log, &faults, &dir).unwrap();
            assert_eq!(crashes, 1, "the fault at call {call} struck once");
            let table = DirTable::open(dir.path()).unwrap();
            assert_each_once(
                &table,
                &events,
                &format!("a crash at call {call}, {when:?}"),
            );
            tried += 1;
        }
    }
    assert_eq!(tried, 2 * calls);
}
