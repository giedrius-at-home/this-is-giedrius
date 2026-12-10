//! Milestone 5: checkpoints.
//!
//! Run with `cargo test --test m5_checkpoints`.
//!
//! A table of appends, deletes, compactions by hand and stream batches is
//! loaded at every version, and each load must equal the test's own
//! replay of the whole log while fetching no more than the pointer, one
//! checkpoint and the commits after it. Then the pointer is made stale,
//! wrong and missing, and the loads must stay right.

mod common;

use common::{DAY_07, DAY_08, Rng, Setup, trip, trips};
use table_log::{
    Action, Error, Failure, LAST_CHECKPOINT, LastCheckpoint, Op, Predicate, Snapshot, Store,
    checkpoint_path, commit_path, encode_checkpoint, encode_commit, parse_checkpoint,
};

/// A table of `n` versions after the first: appends of two days, deletes
/// that rewrite a file, and stream batches that record a `txn`.
fn busy(interval: Option<&str>, n: u64) -> Setup {
    let setup = match interval {
        Some(k) => Setup::trips_with(&[("delta.checkpointInterval", k)]),
        None => Setup::trips(),
    };
    let mut rng = Rng::new(21);
    let mut next = 1;
    while setup.table.latest_version().unwrap() < n {
        setup.clock.advance(common::MINUTE);
        match rng.below(4) {
            0 | 1 => {
                let dt = if rng.below(2) == 0 { DAY_07 } else { DAY_08 };
                setup.table.append(&trips(next, 3, dt, &mut rng)).unwrap();
                next += 3;
            }
            2 => {
                // A delete by hand: rewrite one file without its first row.
                let mut tx = setup.table.begin().unwrap();
                let files = tx.scan(&Predicate::True);
                if files.is_empty() {
                    continue;
                }
                let file = files[rng.below(files.len() as u64) as usize].clone();
                let mut rows = tx.read_file(&file).unwrap();
                rows.remove(0);
                tx.remove(&file.path, true).unwrap();
                tx.write(&rows, true).unwrap();
                tx.commit("DELETE").unwrap();
            }
            _ => {
                // A stream's batch, with its txn.
                let mut tx = setup.table.begin().unwrap();
                let batch = tx.txn_version("checkins-stream").unwrap_or(-1) + 1;
                tx.write(&trips(next, 2, DAY_08, &mut rng), true).unwrap();
                tx.set_txn("checkins-stream", batch);
                tx.commit("STREAMING UPDATE").unwrap();
                next += 2;
            }
        }
    }
    setup
}

#[test]
fn every_tenth_commit_writes_a_checkpoint_and_the_pointer() {
    let setup = busy(None, 25);
    let checkpoints: Vec<String> = setup
        .store
        .paths()
        .into_iter()
        .filter(|p| p.contains(".checkpoint."))
        .collect();
    assert_eq!(checkpoints, [checkpoint_path(10), checkpoint_path(20)]);
    let pointer = LastCheckpoint::parse(&setup.store.peek(LAST_CHECKPOINT).unwrap()).unwrap();
    let at_20 = setup.replayed(20);
    assert_eq!(
        pointer,
        LastCheckpoint {
            version: 20,
            size: at_20.actions().len() as u64,
        }
    );
    assert_eq!(
        setup.store.peek(LAST_CHECKPOINT).unwrap(),
        format!("{{\"version\":20,\"size\":{}}}", at_20.actions().len()).into_bytes()
    );
    // The checkpoint is its own line, then the replayed state's actions.
    let bytes = setup.store.peek(&checkpoint_path(20)).unwrap();
    assert_eq!(bytes, encode_checkpoint(&at_20));
    let first_line = format!(
        "{{\"checkpoint\":{{\"version\":20,\"timestamp\":{}}}}}\n",
        at_20.timestamp()
    );
    assert!(
        String::from_utf8(bytes.clone())
            .unwrap()
            .starts_with(&first_line)
    );
    assert_eq!(&bytes[first_line.len()..], encode_commit(&at_20.actions()));
    assert_eq!(
        parse_checkpoint(&checkpoint_path(20), &bytes).unwrap(),
        at_20
    );
}

#[test]
fn a_snapshot_as_actions_is_in_checkpoint_order() {
    let setup = busy(None, 12);
    let snapshot = setup.table.snapshot().unwrap();
    let actions = snapshot.actions();
    let kind = |a: &Action| match a {
        Action::Protocol(_) => 0,
        Action::Metadata(_) => 1,
        Action::Txn(_) => 2,
        Action::Add(_) => 3,
        Action::Remove(_) => 4,
        Action::CommitInfo(_) => 5,
    };
    let kinds: Vec<_> = actions.iter().map(kind).collect();
    let mut sorted = kinds.clone();
    sorted.sort();
    assert_eq!(kinds, sorted, "protocol, metaData, txn, add, remove");
    assert_eq!(kinds.iter().filter(|&&k| k < 2).count(), 2);
    assert_eq!(
        kinds.iter().filter(|&&k| k == 3).count(),
        snapshot.files().count()
    );
    assert_eq!(
        kinds.iter().filter(|&&k| k == 4).count(),
        snapshot.tombstones().count()
    );
    let adds: Vec<&str> = actions
        .iter()
        .filter_map(|a| match a {
            Action::Add(f) => Some(f.path.as_str()),
            _ => None,
        })
        .collect();
    let mut in_order = adds.clone();
    in_order.sort();
    assert_eq!(adds, in_order, "adds in order of path");
}

#[test]
fn the_interval_is_the_tables_property() {
    let setup = busy(Some("3"), 10);
    let checkpoints: Vec<String> = setup
        .store
        .paths()
        .into_iter()
        .filter(|p| p.contains(".checkpoint."))
        .collect();
    assert_eq!(checkpoints, [3, 6, 9].map(checkpoint_path));
}

#[test]
fn a_load_equals_a_full_replay_and_fetches_a_bounded_number_of_objects() {
    let setup = busy(None, 45);
    for version in 0..=45u64 {
        let expected = setup.replayed(version);
        setup.store.take_requests();
        let loaded = setup.table.snapshot_at(version).unwrap();
        let requests = setup.store.take_requests();
        assert_eq!(loaded, expected, "version {version}");
        let gets = common::count(&requests, Op::Get);
        // The pointer, then a checkpoint and the commits after it, or the
        // commits from version 0.
        let bound = match version / 10 * 10 {
            0 => 1 + version + 1,
            c => 1 + 1 + (version - c),
        };
        assert!(
            gets as u64 <= bound,
            "version {version}: {gets} gets, more than {bound}: {requests:?}"
        );
        assert_eq!(common::count(&requests, Op::List), 1, "version {version}");
    }
    // The newest, with the pointer at 40.
    setup.store.take_requests();
    assert_eq!(setup.table.snapshot().unwrap(), setup.replayed(45));
    let requests = setup.store.take_requests();
    let got: Vec<&str> = requests
        .iter()
        .filter(|r| r.op == Op::Get)
        .map(|r| r.path.as_str())
        .collect();
    let mut expected = vec![LAST_CHECKPOINT.to_owned(), checkpoint_path(40)];
    expected.extend((41..=45).map(commit_path));
    assert_eq!(got, expected);
    let listing = requests.iter().find(|r| r.op == Op::List).unwrap();
    assert_eq!(listing.path, "_delta_log/");
}

#[test]
fn a_stale_wrong_or_missing_pointer_still_loads_right() {
    let setup = busy(None, 33);
    let newest = setup.replayed(33);
    // Stale: it names 10, and 20 and 30 are there.
    let stale = LastCheckpoint {
        version: 10,
        size: 1,
    };
    setup.store.put(LAST_CHECKPOINT, &stale.to_bytes()).unwrap();
    setup.store.take_requests();
    assert_eq!(setup.table.snapshot().unwrap(), newest);
    let gets: Vec<String> = setup
        .store
        .take_requests()
        .into_iter()
        .filter(|r| r.op == Op::Get)
        .map(|r| r.path)
        .collect();
    assert!(
        gets.contains(&checkpoint_path(30)) && gets.len() <= 5,
        "the newest checkpoint in the listing: {gets:?}"
    );
    // Wrong: it names a checkpoint that is not there, or holds nonsense.
    for pointer in [
        LastCheckpoint {
            version: 25,
            size: 9,
        }
        .to_bytes(),
        LastCheckpoint {
            version: 35,
            size: 9,
        }
        .to_bytes(),
        b"{\"version\":\"thirty\"}".to_vec(),
        b"not json".to_vec(),
    ] {
        setup.store.put(LAST_CHECKPOINT, &pointer).unwrap();
        assert_eq!(setup.table.snapshot().unwrap(), newest);
        assert_eq!(setup.table.snapshot_at(27).unwrap(), setup.replayed(27));
    }
    // Missing.
    setup.store.delete(LAST_CHECKPOINT).unwrap();
    setup.store.take_requests();
    assert_eq!(setup.table.snapshot().unwrap(), newest);
    let gets = common::count(&setup.store.take_requests(), Op::Get);
    assert!(
        gets <= 5,
        "{gets} gets with no pointer: the listing shows 30"
    );
    // A checkpoint that is gone: the log from 0 still has every commit.
    setup.store.remove(&checkpoint_path(30));
    setup.store.remove(&checkpoint_path(20));
    setup.store.remove(&checkpoint_path(10));
    assert_eq!(setup.table.snapshot().unwrap(), newest);
}

#[test]
fn a_pointer_the_store_fails_to_get_is_an_error() {
    let setup = busy(None, 12);
    setup
        .store
        .fail(|r| r.is(Op::Get, LAST_CHECKPOINT), Failure::Before);
    // Not `NotFound`: the reader cannot know whether there is one.
    let failed = setup.table.snapshot();
    assert!(
        matches!(&failed, Err(Error::Io(e)) if e.kind() != std::io::ErrorKind::NotFound),
        "{failed:?}"
    );
    setup.store.heal();
    assert_eq!(setup.table.snapshot().unwrap(), setup.replayed(12));
}

#[test]
fn time_travel_before_the_pointer_uses_an_older_checkpoint() {
    let setup = busy(None, 32);
    setup.store.take_requests();
    assert_eq!(setup.table.snapshot_at(14).unwrap(), setup.replayed(14));
    let gets: Vec<String> = setup
        .store
        .take_requests()
        .into_iter()
        .filter(|r| r.op == Op::Get)
        .map(|r| r.path)
        .collect();
    let mut expected = vec![LAST_CHECKPOINT.to_owned(), checkpoint_path(10)];
    expected.extend((11..=14).map(commit_path));
    assert_eq!(gets, expected);
    let beyond = setup.table.snapshot_at(33);
    assert!(
        matches!(
            beyond,
            Err(Error::VersionNotFound {
                version: 33,
                latest: 32
            })
        ),
        "{beyond:?}"
    );
}

#[test]
fn a_checkpoint_can_be_written_for_any_version() {
    let setup = busy(Some("1000"), 17);
    assert!(setup.store.peek(LAST_CHECKPOINT).is_none());
    setup.table.checkpoint(7).unwrap();
    assert_eq!(
        LastCheckpoint::parse(&setup.store.peek(LAST_CHECKPOINT).unwrap())
            .unwrap()
            .version,
        7
    );
    setup.store.take_requests();
    assert_eq!(setup.table.snapshot().unwrap(), setup.replayed(17));
    let gets = common::count(&setup.store.take_requests(), Op::Get);
    assert_eq!(gets, 2 + 10, "the pointer, the checkpoint and 8 to 17");
    // Writing it again writes the same bytes.
    let before = setup.store.peek(&checkpoint_path(7)).unwrap();
    setup.table.checkpoint(7).unwrap();
    assert_eq!(setup.store.peek(&checkpoint_path(7)).unwrap(), before);
}

#[test]
fn a_checkpoint_keeps_the_timestamp_the_tombstones_and_the_txns() {
    let setup = busy(None, 20);
    let from_checkpoint = setup.table.snapshot_at(20).unwrap();
    let replayed = setup.replayed(20);
    assert_eq!(from_checkpoint.timestamp(), replayed.timestamp());
    assert!(replayed.tombstones().count() > 0 && replayed.txns().count() > 0);
    assert_eq!(
        from_checkpoint.tombstones().collect::<Vec<_>>(),
        replayed.tombstones().collect::<Vec<_>>()
    );
    assert_eq!(
        from_checkpoint.txn_version("checkins-stream"),
        replayed.txn_version("checkins-stream")
    );
    // The commit after a checkpoint stamps its time after the checkpoint's.
    setup.clock.set(0);
    let next = setup
        .table
        .append(&[trip(9_999, "c", "s", 1, DAY_08)])
        .unwrap();
    assert_eq!(
        setup.table.snapshot_at(next.version).unwrap().timestamp(),
        replayed.timestamp() + 1
    );
}

#[test]
fn a_damaged_checkpoint_is_malformed() {
    let setup = busy(None, 12);
    let path = checkpoint_path(10);
    let good = setup.store.peek(&path).unwrap();
    let lines: Vec<&[u8]> = good.split(|&b| b == b'\n').collect();
    let join = |lines: &[&[u8]]| lines.join(&b'\n');
    let mut cases: Vec<(Vec<u8>, usize)> = Vec::new();
    // Another version in the first line.
    cases.push((
        String::from_utf8(good.clone())
            .unwrap()
            .replacen("\"version\":10", "\"version\":11", 1)
            .into_bytes(),
        1,
    ));
    // No first line of its own.
    cases.push((join(&lines[1..]), 1));
    // A bad action on line 3.
    let mut bad = lines.clone();
    bad[2] = b"{\"add\":{}}";
    cases.push((join(&bad), 3));
    // No metaData.
    let without: Vec<&[u8]> = lines
        .iter()
        .copied()
        .filter(|l| !l.starts_with(b"{\"metaData\""))
        .collect();
    cases.push((join(&without), 0));
    for (bytes, line) in cases {
        match parse_checkpoint(&path, &bytes) {
            Err(Error::Malformed {
                path: p, line: l, ..
            }) => {
                assert_eq!((p.as_str(), l), (path.as_str(), line));
            }
            other => panic!("expected Malformed at line {line}: {other:?}"),
        }
        setup.store.put(&path, &bytes).unwrap();
        assert!(
            matches!(setup.table.snapshot(), Err(Error::Malformed { .. })),
            "a load from a damaged checkpoint is an error"
        );
    }
    setup.store.put(&path, &good).unwrap();
    assert!(setup.table.snapshot().is_ok());
}

#[test]
fn a_checkpoint_that_fails_does_not_fail_the_commit() {
    let setup = busy(None, 9);
    setup
        .store
        .fail(|r| r.is(Op::Put, &checkpoint_path(10)), Failure::Before);
    let commit = setup
        .table
        .append(&[trip(9_999, "c", "s", 1, DAY_08)])
        .unwrap();
    assert_eq!(commit.version, 10);
    setup.store.heal();
    assert!(setup.store.peek(&checkpoint_path(10)).is_none());
    assert!(setup.store.peek(LAST_CHECKPOINT).is_none());
    assert_eq!(setup.table.snapshot().unwrap(), setup.replayed(10));
}

#[test]
fn concurrent_writers_still_leave_loads_that_replay_right() {
    let setup = Setup::trips_with(&[("delta.checkpointInterval", "4")]);
    let handles: Vec<_> = (0..4)
        .map(|w| {
            let table = setup.other();
            std::thread::spawn(move || {
                let mut rng = Rng::new(w + 1);
                for i in 0..10 {
                    let first = (w * 100 + i * 3) as i64;
                    table.append(&trips(first, 3, DAY_08, &mut rng)).unwrap();
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    let latest = setup.table.latest_version().unwrap();
    assert_eq!(latest, 40);
    for version in [4, 17, 39, 40] {
        let replayed: Snapshot = setup.replayed(version);
        assert_eq!(setup.table.snapshot_at(version).unwrap(), replayed);
    }
}
