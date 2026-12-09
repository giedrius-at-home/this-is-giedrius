//! Milestone 6: deletes and updates, by copy-on-write.
//!
//! Run with `cargo test --test m6_rows`.
//!
//! A delete must rewrite the files that hold a match and only those,
//! skip the files whose statistics rule the predicate out without opening
//! them, and say what it did. A long run of random deletes and updates is
//! set beside a plain list of rows, step by step. Last, a delete races a
//! stream: an append into the day it read fails it, an append into
//! another day does not.

mod common;

use common::{DAY_07, DAY_08, DAY_09, Rng, Setup, adds, commit_info, removes, trip, trips};
use table_log::{
    ConflictKind, Error, Op, Predicate, Row, RowChange, Value, commit_path, encode_rows, row,
};

fn eq(column: &str, value: impl Into<Value>) -> Predicate {
    Predicate::Eq(column.to_owned(), value.into())
}

/// Six files in 8 December, file f holding trips 100 f to 100 f + 19.
fn six_files() -> Setup {
    let setup = Setup::trips();
    let mut rng = Rng::new(31);
    for f in 0..6 {
        setup
            .table
            .append(&trips(f * 100, 20, DAY_08, &mut rng))
            .unwrap();
    }
    setup
}

fn file_of(setup: &Setup, trip_id: i64) -> String {
    let snapshot = setup.table.snapshot().unwrap();
    snapshot
        .files()
        .find(|f| {
            let s = f.stats.as_ref().unwrap();
            s.min_values["trip_id"] <= Value::Int(trip_id)
                && s.max_values["trip_id"] >= Value::Int(trip_id)
        })
        .unwrap()
        .path
        .clone()
}

#[test]
fn a_delete_rewrites_only_the_file_that_holds_the_row() {
    let setup = six_files();
    let before = setup.rows();
    let old = file_of(&setup, 205);
    let old_size = setup.table.snapshot().unwrap().file(&old).unwrap().size as u64;
    let report = setup.table.delete(&eq("trip_id", 205)).unwrap();
    let actions = setup.commit(7);
    let added = adds(&actions);
    assert_eq!(added.len(), 1);
    assert_eq!(
        report,
        RowChange {
            version: Some(7),
            files_skipped: 5,
            files_read: 1,
            files_rewritten: 1,
            rows_changed: 1,
            bytes_written: added[0].size as u64,
        }
    );
    let info = commit_info(&actions);
    assert_eq!(
        (
            info.operation.as_str(),
            info.read_version,
            info.is_blind_append
        ),
        ("DELETE", Some(6), false)
    );
    assert_eq!(removes(&actions), [old.as_str()]);
    assert!(added[0].data_change);
    // The new file is the old one without one row's line.
    let gone: Vec<Row> = before
        .iter()
        .filter(|r| r["trip_id"] == Value::Int(205))
        .map(|r| {
            let mut r = r.clone();
            r.remove("dt");
            r
        })
        .collect();
    assert_eq!(
        report.bytes_written,
        old_size - encode_rows(&gone).len() as u64,
        "copy-on-write: the whole file again, less one row"
    );
    let after = setup.rows();
    assert_eq!(after.len(), 119);
    assert_eq!(
        after,
        before
            .into_iter()
            .filter(|r| r["trip_id"] != Value::Int(205))
            .collect::<Vec<_>>()
    );
    // The rows of the rewritten file keep their order.
    let snapshot = setup.table.snapshot().unwrap();
    let rewritten = snapshot.file(&added[0].path).unwrap();
    let ids: Vec<Value> = setup
        .table
        .read_file(rewritten)
        .unwrap()
        .into_iter()
        .map(|r| r["trip_id"].clone())
        .collect();
    let expected: Vec<Value> = (200..220).filter(|&id| id != 205).map(Value::Int).collect();
    assert_eq!(ids, expected);
}

#[test]
fn a_delete_of_every_row_of_a_file_adds_no_file() {
    let setup = six_files();
    let old = file_of(&setup, 300);
    let report = setup
        .table
        .delete(&Predicate::And(vec![
            Predicate::Ge("trip_id".to_owned(), Value::Int(300)),
            Predicate::Lt("trip_id".to_owned(), Value::Int(320)),
        ]))
        .unwrap();
    assert_eq!(
        (
            report.files_rewritten,
            report.rows_changed,
            report.bytes_written
        ),
        (1, 20, 0)
    );
    let actions = setup.commit(7);
    assert_eq!(removes(&actions), [old.as_str()]);
    assert!(adds(&actions).is_empty());
    assert_eq!(setup.rows().len(), 100);
}

#[test]
fn a_file_read_without_a_match_is_left_and_no_match_commits_nothing() {
    let setup = six_files();
    // Station "Hoorn" lies inside every file's range of stations, so the
    // file of trip 205 must be read to learn that it holds no match.
    let report = setup
        .table
        .delete(&Predicate::And(vec![
            eq("trip_id", 205),
            eq("station", "Hoorn"),
        ]))
        .unwrap();
    assert_eq!(
        report,
        RowChange {
            version: None,
            files_skipped: 5,
            files_read: 1,
            files_rewritten: 0,
            rows_changed: 0,
            bytes_written: 0,
        }
    );
    let report = setup.table.delete(&eq("trip_id", 99_999)).unwrap();
    assert_eq!(
        (report.version, report.files_skipped, report.files_read),
        (None, 6, 0)
    );
    let report = setup.table.delete(&eq("dt", DAY_09)).unwrap();
    assert_eq!((report.version, report.files_skipped), (None, 6));
    assert_eq!(
        setup.versions(),
        (0..=6).collect::<Vec<_>>(),
        "nothing committed"
    );
}

#[test]
fn an_update_sets_the_columns_of_the_matching_rows() {
    let setup = six_files();
    let before = setup.rows();
    let holders: std::collections::BTreeSet<String> = {
        let snapshot = setup.table.snapshot().unwrap();
        snapshot
            .files()
            .filter(|f| {
                setup
                    .table
                    .read_file(f)
                    .unwrap()
                    .iter()
                    .any(|r| r["card_id"] == Value::from("c17"))
            })
            .map(|f| f.path.clone())
            .collect()
    };
    assert!(!holders.is_empty());
    let set = row([
        ("fare_cents", Value::Int(0)),
        ("station", Value::from("Zwolle")),
    ]);
    let report = setup.table.update(&eq("card_id", "c17"), &set).unwrap();
    let actions = setup.commit(7);
    assert_eq!(commit_info(&actions).operation, "UPDATE");
    assert_eq!(
        removes(&actions)
            .into_iter()
            .map(str::to_owned)
            .collect::<std::collections::BTreeSet<_>>(),
        holders,
        "exactly the files that hold card c17"
    );
    assert_eq!(report.files_rewritten, holders.len());
    let changed = before
        .iter()
        .filter(|r| r["card_id"] == Value::from("c17"))
        .count() as u64;
    assert_eq!(report.rows_changed, changed);
    let mut expected: Vec<Row> = before
        .into_iter()
        .map(|mut r| {
            if r["card_id"] == Value::from("c17") {
                r.insert("fare_cents".to_owned(), Value::Int(0));
                r.insert("station".to_owned(), Value::from("Zwolle"));
            }
            r
        })
        .collect();
    expected.sort();
    assert_eq!(setup.rows(), expected);
}

#[test]
fn an_update_of_the_partition_column_moves_the_row() {
    let setup = six_files();
    let report = setup
        .table
        .update(&eq("trip_id", 205), &row([("dt", Value::from(DAY_09))]))
        .unwrap();
    assert_eq!(report.files_rewritten, 1);
    let actions = setup.commit(7);
    let added = adds(&actions);
    assert_eq!(added.len(), 2, "one file in each day: {added:?}");
    let days: Vec<&str> = added
        .iter()
        .map(|a| a.partition_values["dt"].as_str())
        .collect();
    assert!(days.contains(&DAY_08) && days.contains(&DAY_09));
    let snapshot = setup.table.snapshot().unwrap();
    let moved = setup.table.read(&snapshot, &eq("dt", DAY_09)).unwrap();
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0]["trip_id"], Value::Int(205));
    assert_eq!(setup.rows().len(), 120);
}

#[test]
fn an_update_the_schema_refuses_commits_nothing() {
    let setup = six_files();
    for set in [
        row([("fare_cents", Value::from("free"))]),
        row([("operator", Value::from("NS"))]),
        row([("dt", Value::Null)]),
    ] {
        let updated = setup.table.update(&eq("trip_id", 205), &set);
        assert!(
            matches!(updated, Err(Error::BadRow(_))),
            "{set:?}: {updated:?}"
        );
    }
    assert_eq!(setup.versions().len(), 7);
}

#[test]
fn many_deletes_and_updates_agree_with_a_plain_list_of_rows() {
    let setup = Setup::trips();
    let mut rng = Rng::new(41);
    let days = [DAY_07, DAY_08, DAY_09];
    let mut model: Vec<Row> = Vec::new();
    for f in 0..12 {
        let rows = trips(
            f * 30,
            10 + rng.below(20) as i64,
            days[f as usize % 3],
            &mut rng,
        );
        setup.table.append(&rows).unwrap();
        model.extend(rows);
    }
    for step in 0..60 {
        let predicate = random_predicate(&mut rng);
        let snapshot = setup.table.snapshot().unwrap();
        let live = snapshot.files().count();
        let holding = snapshot
            .files()
            .filter(|f| {
                setup
                    .table
                    .read_file(f)
                    .unwrap()
                    .iter()
                    .any(|r| predicate.matches(r))
            })
            .count();
        let matching = model.iter().filter(|r| predicate.matches(r)).count() as u64;
        let report = if step % 2 == 0 {
            model.retain(|r| !predicate.matches(r));
            setup.table.delete(&predicate).unwrap()
        } else {
            let fare = Value::Int(rng.below(1_000) as i64);
            for r in &mut model {
                if predicate.matches(r) {
                    r.insert("fare_cents".to_owned(), fare.clone());
                }
            }
            setup
                .table
                .update(&predicate, &row([("fare_cents", fare)]))
                .unwrap()
        };
        assert_eq!(report.rows_changed, matching, "step {step}: {predicate:?}");
        assert_eq!(
            report.files_rewritten, holding,
            "step {step}: {predicate:?}"
        );
        assert_eq!(
            report.files_skipped + report.files_read,
            live,
            "step {step}"
        );
        assert_eq!(report.version.is_some(), matching > 0, "step {step}");
        let mut expected = model.clone();
        expected.sort();
        assert_eq!(setup.rows(), expected, "step {step}: {predicate:?}");
    }
}

fn random_predicate(rng: &mut Rng) -> Predicate {
    let id = Value::Int(rng.below(360) as i64);
    let card = Value::from(format!("c{:02}", rng.below(50)));
    match rng.below(6) {
        0 => Predicate::Eq("trip_id".to_owned(), id),
        1 => Predicate::Lt("trip_id".to_owned(), Value::Int(rng.below(60) as i64)),
        2 => Predicate::Eq("card_id".to_owned(), card),
        3 => Predicate::And(vec![
            Predicate::Eq("dt".to_owned(), Value::from(DAY_08)),
            Predicate::Gt("fare_cents".to_owned(), Value::Int(800)),
        ]),
        4 => Predicate::In(
            "trip_id".to_owned(),
            (0..5).map(|_| Value::Int(rng.below(360) as i64)).collect(),
        ),
        _ => Predicate::Ge("trip_id".to_owned(), Value::Int(300 + rng.below(60) as i64)),
    }
}

#[test]
fn a_delete_fails_on_an_append_into_its_day_and_retries_past_another() {
    for (stream_day, fails) in [(DAY_08, true), (DAY_09, false), (DAY_07, false)] {
        let setup = six_files();
        let stream = setup.other();
        setup.store.interrupt(
            |r| r.is(Op::PutIfAbsent, &commit_path(7)),
            move || {
                stream
                    .append(&[trip(9_000, "c17", "Gouda", 250, stream_day)])
                    .unwrap();
            },
        );
        let deleted = setup.table.delete(&Predicate::And(vec![
            eq("dt", DAY_08),
            eq("card_id", "c17"),
        ]));
        match (deleted, fails) {
            (
                Err(Error::Conflict {
                    kind: ConflictKind::ConcurrentAppend,
                    version: 7,
                }),
                true,
            ) => {
                // The check-in that arrived is still there, and so is every
                // row the delete would have removed.
                assert_eq!(setup.versions(), (0..=7).collect::<Vec<_>>());
            }
            (Ok(report), false) => {
                assert_eq!(report.version, Some(8));
                let snapshot = setup.table.snapshot().unwrap();
                let left = setup.table.read(&snapshot, &eq("card_id", "c17")).unwrap();
                assert_eq!(left.len(), 1, "only the stream's check-in");
                assert_eq!(left[0]["dt"], Value::from(stream_day));
            }
            (other, _) => panic!("the stream wrote to {stream_day}: {other:?}"),
        }
    }
}
