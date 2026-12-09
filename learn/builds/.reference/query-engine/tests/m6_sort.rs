//! Milestone 6: `ORDER BY` on several keys, and a heap for `LIMIT`.
//!
//! Run with `cargo test --test m6_sort`.
//!
//! First the order of two values, NULLs and floats included. Then whole
//! sorts against the model's `sort_by`, row for row: a sort here is
//! stable, so the order is fixed even where keys tie. Last the top-N,
//! which must give exactly the first rows of the same sort, ties and all.

mod support;

use std::cmp::Ordering;
use std::sync::Arc;

use query_engine::{DataType, Error, Plan, SortKey, compare_values, execute, physical, top_n};
use support::{
    BATCH_SIZES, NULL, Row, assert_rows_in_order, assert_well_formed, boolean, float, int, run,
    schema, table, text, trips, trips_schema,
};

#[test]
fn nulls_go_where_the_key_says_in_either_direction() {
    use Ordering::*;
    for descending in [false, true] {
        assert_eq!(compare_values(&NULL, &int(1), descending, true), Less);
        assert_eq!(compare_values(&NULL, &int(1), descending, false), Greater);
        assert_eq!(compare_values(&int(1), &NULL, descending, true), Greater);
        assert_eq!(compare_values(&int(1), &NULL, descending, false), Less);
        assert_eq!(compare_values(&NULL, &NULL, descending, true), Equal);
        assert_eq!(compare_values(&NULL, &NULL, descending, false), Equal);
    }
}

#[test]
fn values_compare_by_their_type_and_descending_reverses_them() {
    use Ordering::*;
    let asc = |a: &query_engine::Value, b: &query_engine::Value| compare_values(a, b, false, false);
    assert_eq!(asc(&int(-3), &int(2)), Less);
    assert_eq!(compare_values(&int(-3), &int(2), true, false), Greater);
    assert_eq!(asc(&int(7), &int(7)), Equal);
    assert_eq!(asc(&text("Zwolle"), &text("almere")), Less, "byte by byte");
    assert_eq!(asc(&text("Den"), &text("Den Haag")), Less);
    assert_eq!(asc(&text(""), &text("A")), Less);
    assert_eq!(asc(&boolean(false), &boolean(true)), Less);
    assert_eq!(
        asc(&float(-0.0), &float(0.0)),
        Less,
        "total order: -0.0 first"
    );
    assert_eq!(
        asc(&float(f64::NAN), &float(f64::INFINITY)),
        Greater,
        "NaN last"
    );
    assert_eq!(asc(&float(f64::NEG_INFINITY), &float(-1e308)), Less);
    assert_eq!(
        compare_values(&float(1.5), &float(2.5), true, true),
        Greater
    );
}

fn check(plan: &Plan, what: &str) {
    let result = execute(plan).unwrap_or_else(|e| panic!("{what}: {plan}{e}"));
    let (names, want) = run(plan);
    assert_well_formed(&result, &names, what);
    assert_rows_in_order(&result.rows(), &want, &format!("{what}\n{plan}"));
}

fn orders() -> Vec<Vec<SortKey>> {
    vec![
        vec![SortKey::asc("t.fare")],
        vec![SortKey::desc("t.fare")],
        vec![SortKey::desc("t.fare").nulls_first()],
        vec![SortKey::asc("t.line").nulls_first(), SortKey::desc("t.km")],
        vec![
            SortKey::desc("t.night"),
            SortKey::asc("t.station"),
            SortKey::desc("t.line"),
        ],
        vec![SortKey::asc("t.km").nulls_first(), SortKey::asc("t.id")],
        vec![SortKey::asc("t.station")],
    ]
}

#[test]
fn a_sort_agrees_with_the_model_row_for_row() {
    let rows = trips(2_600, 15, 15, 12);
    for batch_rows in BATCH_SIZES {
        let data = table(&trips_schema(), &rows, batch_rows);
        for keys in orders() {
            let plan = Plan::scan("t", Arc::clone(&data)).sort(keys);
            check(&plan, &format!("batches of {batch_rows}"));
        }
    }
}

#[test]
fn rows_with_equal_keys_keep_their_order() {
    let s = schema(&[("k", DataType::Int64), ("seq", DataType::Int64)]);
    let rows: Vec<Row> = (0..3_000).map(|i| vec![int(i % 3), int(i)]).collect();
    let plan = Plan::scan("t", table(&s, &rows, 1000)).sort(vec![SortKey::desc("t.k")]);
    let sorted = execute(&plan).unwrap().rows();
    let seq = |row: &Row| match row[1] {
        query_engine::Value::Int64(n) => n,
        _ => unreachable!("seq is never NULL"),
    };
    for pair in sorted.windows(2) {
        if pair[0][0] == pair[1][0] {
            assert!(
                seq(&pair[0]) < seq(&pair[1]),
                "{:?} before {:?}: ties keep the input's order",
                pair[0],
                pair[1]
            );
        }
    }
    assert_eq!(sorted[0], [int(2), int(2)]);
}

#[test]
fn a_limit_on_a_sort_gives_the_first_rows_of_the_sort_ties_and_all() {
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
    for batch_rows in [1, 1024] {
        let data = table(&trips_schema(), &rows, batch_rows);
        for keys in orders() {
            for n in [0, 1, 2, 10, 1023, 1024, 1025, 2_199, 2_200, 5_000] {
                let plan = Plan::scan("t", Arc::clone(&data))
                    .sort(keys.clone())
                    .limit(n);
                check(&plan, &format!("LIMIT {n}, batches of {batch_rows}"));
            }
        }
    }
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
        let input = physical(&Plan::scan("t", Arc::clone(&data))).unwrap();
        let mut op = top_n(input, &keys, n).unwrap();
        let mut got = Vec::new();
        while let Some(batch) = op.next() {
            assert!(
                (1..=1024).contains(&batch.len()),
                "a batch of {} rows",
                batch.len()
            );
            got.extend((0..batch.len()).map(|i| batch.row(i)));
        }
        assert_rows_in_order(&got, &all[..n.min(all.len())], &format!("top {n}"));
    }
}

#[test]
fn a_sort_of_nothing_is_nothing() {
    let data = table(&trips_schema(), &[], 8);
    let plan = Plan::scan("t", Arc::clone(&data)).sort(vec![SortKey::asc("t.id")]);
    assert!(execute(&plan).unwrap().batches().is_empty());
    assert!(execute(&plan.limit(3)).unwrap().batches().is_empty());
}

#[test]
fn a_sort_is_checked_before_it_runs() {
    let data = table(&trips_schema(), &trips(4, 2, 0, 1), 8);
    let scan = || Plan::scan("t", Arc::clone(&data));
    assert_eq!(
        scan().sort(vec![SortKey::asc("t.km")]).schema().unwrap(),
        scan().schema().unwrap()
    );
    let refused = |plan: Plan| execute(&plan).err().unwrap_or_else(|| panic!("{plan} ran"));
    assert!(matches!(
        refused(scan().sort(vec![SortKey::asc("km")])),
        Error::UnknownColumn(_)
    ));
    assert!(matches!(
        refused(scan().sort(vec![SortKey::asc("t.nope")]).limit(1)),
        Error::UnknownColumn(_)
    ));
    assert!(matches!(refused(scan().sort(vec![])), Error::Type(_)));
}
