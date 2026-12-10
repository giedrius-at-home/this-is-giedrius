//! Milestone 8: idempotent writers.
//!
//! Run with `cargo test --test m8_idempotent`.
//!
//! A stream writes numbered batches. It is stopped at every single
//! request it sends to the store, once before the request is carried out
//! and once after (an answer lost on the way back), one run for each,
//! then started again from its first batch; every batch's rows must be in
//! the table exactly once. Two runs of one application at once must
//! conflict, and the loser, run again, must write nothing.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{DAY_08, MINUTE, Rng, Setup, adds, commit_info, trips};
use table_log::{
    Action, ConflictKind, Error, Failure, Op, Predicate, Row, Txn, Value, commit_path,
};

const APP: &str = "checkins-stream";

fn batch(n: i64) -> Vec<Row> {
    let mut rng = Rng::new(n as u64 + 1);
    trips(n * 10, 3, DAY_08, &mut rng)
}

#[test]
fn a_batch_is_committed_once_with_its_txn() {
    let setup = Setup::trips();
    setup.clock.set(common::T0 + MINUTE);
    let commit = setup
        .table
        .append_batch(APP, 0, &batch(0))
        .unwrap()
        .unwrap();
    assert_eq!(commit.version, 1);
    let actions = setup.commit(1);
    let info = commit_info(&actions);
    assert_eq!(
        (
            info.operation.as_str(),
            info.is_blind_append,
            info.read_version
        ),
        ("STREAMING UPDATE", true, Some(0)),
        "a stream's batch is a blind append: looking up its app id reads no file"
    );
    assert!(actions.contains(&Action::Txn(Txn {
        app_id: APP.to_owned(),
        version: 0,
        last_updated: Some(info.timestamp),
    })));
    assert_eq!(adds(&actions).len(), 1);
    assert_eq!(setup.table.snapshot().unwrap().txn_version(APP), Some(0));

    // The same batch again writes nothing at all: no commit, no file.
    let files = setup.store.paths().len();
    assert_eq!(setup.table.append_batch(APP, 0, &batch(0)).unwrap(), None);
    assert_eq!(setup.store.paths().len(), files);
    // The next batch, then the older ones: at or below the recorded
    // number, a batch is skipped.
    assert_eq!(
        setup
            .table
            .append_batch(APP, 1, &batch(1))
            .unwrap()
            .map(|c| c.version),
        Some(2)
    );
    assert_eq!(setup.table.append_batch(APP, 1, &batch(1)).unwrap(), None);
    assert_eq!(setup.table.append_batch(APP, 0, &batch(0)).unwrap(), None);
    assert_eq!(setup.rows().len(), 6);
    // A gap is allowed: the number is the application's own.
    assert!(
        setup
            .table
            .append_batch(APP, 7, &batch(7))
            .unwrap()
            .is_some()
    );
    assert_eq!(setup.table.snapshot().unwrap().txn_version(APP), Some(7));
    // Another application has a counter of its own.
    assert!(
        setup
            .table
            .append_batch("corrections", 0, &batch(20))
            .unwrap()
            .is_some()
    );
    let snapshot = setup.table.snapshot().unwrap();
    assert_eq!(snapshot.txn_version("corrections"), Some(0));
    assert_eq!(snapshot.txn_version(APP), Some(7));
}

#[test]
fn a_lost_answer_does_not_write_the_batch_twice() {
    let setup = Setup::trips();
    setup.table.append_batch(APP, 0, &batch(0)).unwrap();
    // The create of version 2 succeeds, and its answer is lost.
    setup
        .store
        .fail(|r| r.is(Op::PutIfAbsent, &commit_path(2)), Failure::After);
    let lost = setup.table.append_batch(APP, 1, &batch(1));
    assert!(matches!(lost, Err(Error::Io(_))), "{lost:?}");
    setup.store.heal();
    assert_eq!(setup.versions(), [0, 1, 2], "it was committed all the same");
    // The writer cannot know; it runs the batch again.
    assert_eq!(setup.table.append_batch(APP, 1, &batch(1)).unwrap(), None);
    assert_eq!(setup.rows().len(), 6);
}

#[test]
fn two_runs_of_one_application_at_once_conflict() {
    let setup = Setup::trips();
    setup.table.append_batch(APP, 0, &batch(0)).unwrap();
    // While run A is about to create version 2, run B commits the same
    // batch.
    let b = setup.other();
    setup.store.interrupt(
        |r| r.is(Op::PutIfAbsent, &commit_path(2)),
        move || {
            assert!(b.append_batch(APP, 1, &batch(1)).unwrap().is_some());
        },
    );
    let a = setup.table.append_batch(APP, 1, &batch(1));
    assert!(
        matches!(
            a,
            Err(Error::Conflict {
                kind: ConflictKind::ConcurrentTransaction,
                version: 2
            })
        ),
        "{a:?}"
    );
    assert_eq!(setup.table.append_batch(APP, 1, &batch(1)).unwrap(), None);
    assert_eq!(setup.rows().len(), 6);

    // Two applications at once do not conflict: the loser retries.
    let other = setup.other();
    setup.store.interrupt(
        |r| r.is(Op::PutIfAbsent, &commit_path(3)),
        move || {
            assert!(
                other
                    .append_batch("corrections", 0, &batch(30))
                    .unwrap()
                    .is_some()
            );
        },
    );
    let retried = setup
        .table
        .append_batch(APP, 2, &batch(2))
        .unwrap()
        .unwrap();
    assert_eq!((retried.version, retried.attempts), (4, 2));
}

/// Runs the stream's batches `0..n`, stopping at the first error, as a
/// process that died would.
fn run_stream(table: &table_log::Table, n: i64) -> Result<(), Error> {
    for b in 0..n {
        table.append_batch(APP, b, &batch(b))?;
    }
    Ok(())
}

fn expected_rows(n: i64) -> Vec<Row> {
    let mut rows: Vec<Row> = (0..n).flat_map(batch).collect();
    rows.sort();
    rows
}

#[test]
fn a_stream_stopped_at_any_request_writes_every_batch_once() {
    const BATCHES: i64 = 4;
    // A run that is not stopped: how many requests it sends.
    let clean = Setup::trips();
    clean.store.take_requests();
    run_stream(&clean.table, BATCHES).unwrap();
    let total = clean.store.take_requests().len();
    assert!(total > 20, "{total} requests");
    let mut stopped = 0;
    for failure in [Failure::Before, Failure::After] {
        for at in 0..total {
            let setup = Setup::trips();
            let seen = Arc::new(AtomicUsize::new(0));
            let counter = seen.clone();
            setup.store.fail(
                move |_| counter.fetch_add(1, Ordering::SeqCst) == at,
                failure,
            );
            if run_stream(&setup.table, BATCHES).is_err() {
                stopped += 1;
            }
            // Started again from its first batch, as it would be after a
            // crash, with its checkpoint lost.
            setup.store.heal();
            run_stream(&setup.table, BATCHES).unwrap();
            assert_eq!(
                setup.rows(),
                expected_rows(BATCHES),
                "{failure:?} at request {at}"
            );
            assert_eq!(
                setup.table.snapshot().unwrap().txn_version(APP),
                Some(BATCHES - 1)
            );
        }
    }
    assert!(stopped >= total, "only {stopped} runs were stopped");
}

#[test]
fn the_txn_survives_a_checkpoint() {
    let setup = Setup::trips();
    for b in 0..12 {
        setup.table.append_batch(APP, b, &batch(b)).unwrap();
    }
    assert!(setup.store.peek(&table_log::checkpoint_path(10)).is_some());
    // Load from the checkpoint at 10 and the two commits after it.
    let snapshot = setup.table.snapshot().unwrap();
    assert_eq!(snapshot.txn_version(APP), Some(11));
    assert_eq!(setup.table.append_batch(APP, 9, &batch(9)).unwrap(), None);
    assert_eq!(setup.table.append_batch(APP, 11, &batch(11)).unwrap(), None);
    let rows = setup
        .table
        .read(
            &snapshot,
            &Predicate::Ge("trip_id".to_owned(), Value::Int(0)),
        )
        .unwrap();
    assert_eq!(rows.len(), 36);
    assert_eq!(
        rows.iter()
            .filter(|r| r["trip_id"] == Value::Int(90))
            .count(),
        1
    );
}
