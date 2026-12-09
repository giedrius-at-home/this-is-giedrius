//! Milestone 6, optional: a heap for `ORDER BY ... LIMIT n`.
//!
//! Run with `cargo test --test m6_top_n`.
//!
//! `top_n` must give exactly the first `n` rows of the sort that was
//! written for you, ties and all, in batches of 1 to 1 024 rows. The
//! milestone is optional: the later ones do not need it, and without it a
//! `LIMIT` on a sort sorts every row first.

mod support;

use std::sync::Arc;

use query_engine::{Error, Plan, Row, SortKey, physical, top_n};
use support::{assert_rows_in_order, int, run, table, trips, trips_schema};

/// The rows of `top_n` over a scan of `data`, checking each batch's size.
fn top(data: &Arc<query_engine::Table>, keys: &[SortKey], n: usize) -> Vec<Row> {
    let input = physical(&Plan::scan("t", Arc::clone(data))).unwrap();
    let mut op = top_n(input, keys, n).unwrap();
    let mut got = Vec::new();
    while let Some(batch) = op.next() {
        assert!(
            (1..=1024).contains(&batch.len()),
            "a batch of {} rows",
            batch.len()
        );
        got.extend((0..batch.len()).map(|i| batch.row(i)));
    }
    assert!(op.next().is_none(), "after the end, the end again");
    got
}

#[test]
fn top_n_is_the_first_n_of_the_sort() {
    let rows = trips(1_500, 4, 30, 33);
    let data = table(&trips_schema(), &rows, 100);
    let keys = vec![
        SortKey::asc("t.line"),
        SortKey::desc("t.night").nulls_first(),
    ];
    let sorted = Plan::scan("t", Arc::clone(&data)).sort(keys.clone());
    let (_, all) = run(&sorted);
    for n in [0, 1, 3, 999, 1_500, 1_600] {
        let got = top(&data, &keys, n);
        assert_rows_in_order(&got, &all[..n.min(all.len())], &format!("top {n}"));
    }
}

#[test]
fn of_rows_that_tie_the_top_n_keeps_the_earliest() {
    // Few distinct fares and lines, so that the n-th row ties with others.
    let rows: Vec<Row> = trips(2_200, 5, 20, 21)
        .into_iter()
        .map(|mut r| {
            if let query_engine::Value::Int64(f) = r[3] {
                r[3] = int(f.rem_euclid(5));
            }
            r
        })
        .collect();
    let orders = [
        vec![SortKey::asc("t.fare")],
        vec![
            SortKey::desc("t.fare").nulls_first(),
            SortKey::asc("t.line"),
        ],
        vec![
            SortKey::asc("t.line").nulls_first(),
            SortKey::desc("t.night"),
        ],
    ];
    for batch_rows in [1, 1024] {
        let data = table(&trips_schema(), &rows, batch_rows);
        for keys in &orders {
            let (_, all) = run(&Plan::scan("t", Arc::clone(&data)).sort(keys.clone()));
            for n in [1, 2, 10, 1023, 1024, 1025, 2_199, 2_200] {
                let got = top(&data, keys, n);
                assert_rows_in_order(
                    &got,
                    &all[..n.min(all.len())],
                    &format!("top {n}, batches of {batch_rows}"),
                );
            }
        }
    }
}

#[test]
fn a_top_n_of_nothing_is_nothing_and_its_keys_are_checked() {
    let empty = table(&trips_schema(), &[], 8);
    assert!(top(&empty, &[SortKey::asc("t.id")], 5).is_empty());
    let data = table(&trips_schema(), &trips(10, 2, 0, 1), 8);
    let input = physical(&Plan::scan("t", Arc::clone(&data))).unwrap();
    assert!(matches!(
        top_n(input, &[SortKey::asc("t.nope")], 3).err(),
        Some(Error::UnknownColumn(_))
    ));
}
